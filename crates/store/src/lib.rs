//! Crucible's state in SQLite. One process writes; a decision's events, records, receipt and effects are
//! stored in one transaction, so after a crash all of it is there or none of it.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use crucible_core::{Decision, Effect, State};
use crucible_proto::{
    Command, CommandId, Conversation, Event, Item, ItemId, ItemKind, Overview, Thread, ThreadId, Time, Turn,
    Usage,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Each entry brings the schema one version further. Released entries never change.
const MIGRATIONS: &[&str] = &[
    include_str!("schema.sql"),
    "CREATE TABLE terms (id TEXT PRIMARY KEY, data TEXT NOT NULL) STRICT;",
    // Turns the user went back from. They are no longer shown, but what they used stays counted.
    "ALTER TABLE turns ADD COLUMN cut INTEGER NOT NULL DEFAULT 0;",
    "CREATE TABLE defaults (id TEXT PRIMARY KEY, data TEXT NOT NULL) STRICT;",
    // Whether whole worktrees go was one of the terms before.
    "CREATE TABLE trees (id TEXT PRIMARY KEY, data TEXT NOT NULL) STRICT;
     INSERT INTO trees SELECT 'all',
         json_object('clearing', json_object('settled', json_extract(data, '$.clean'), 'keep', 'any'))
     FROM terms WHERE json_extract(data, '$.worktrees') AND json_extract(data, '$.clean') > 0;",
    "CREATE TABLE repos (id TEXT PRIMARY KEY, data TEXT NOT NULL) STRICT;",
];
/// How many events a reconnecting client can catch up on.
const EVENT_WINDOW: u64 = 20_000;
/// How long a command can be repeated and still gets its first answer.
const RECEIPT_TIME: Time = 7 * 24 * 60 * 60 * 1000;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("unreadable record: {0}")]
    Json(#[from] serde_json::Error),
    #[error("the database was written by a newer version (schema {found}, this version knows {known})")]
    Newer { found: usize, known: usize },
    #[error("file: {0}")]
    File(#[from] std::io::Error),
    #[error("the database is damaged: {0}")]
    Damaged(String),
    #[error("this command id was already used for something else")]
    DifferentCommand,
}

impl StoreError {
    /// Whether the file itself is the problem, and not for example a full drive.
    pub fn is_damage(&self) -> bool {
        use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
        match self {
            Self::Damaged(_) | Self::Json(_) => true,
            Self::Sqlite(error) => matches!(error.sqlite_error_code(), Some(DatabaseCorrupt | NotADatabase)),
            _ => false,
        }
    }
}

type Result<T, E = StoreError> = std::result::Result<T, E>;

pub struct Store {
    db: Connection,
}

/// An effect that was stored and may or may not have been carried out.
#[derive(Clone, Debug, PartialEq)]
pub struct Pending {
    pub id: i64,
    pub effect: Effect,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(mut db: Connection) -> Result<Self> {
        db.pragma_update(None, "journal_mode", "WAL")?;
        // A power cut can lose the last moments, but never leaves half a transaction.
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.busy_timeout(std::time::Duration::from_secs(5))?;
        check(&db)?;
        let found: usize = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if found > MIGRATIONS.len() {
            return Err(StoreError::Newer { found, known: MIGRATIONS.len() });
        }
        let tx = db.transaction()?;
        for migration in &MIGRATIONS[found..] {
            tx.execute_batch(migration)?;
        }
        tx.pragma_update(None, "user_version", MIGRATIONS.len())?;
        tx.commit()?;
        Ok(Self { db })
    }

    /// The state as the last commit left it.
    pub fn load(&self) -> Result<State> {
        let mut state = State::new(Overview {
            projects: self.all("SELECT data FROM projects ORDER BY id")?,
            threads: self.all("SELECT data FROM threads ORDER BY id")?,
            turns: self.all(
                "SELECT data FROM turns WHERE position IN (SELECT max(position) FROM turns WHERE cut = 0 GROUP BY thread)",
            )?,
            requests: self.all("SELECT data FROM requests ORDER BY id")?,
            terms: self.all("SELECT data FROM terms")?.pop().unwrap_or_default(),
            defaults: self.all("SELECT data FROM defaults")?.pop().unwrap_or_default(),
            trees: self.all("SELECT data FROM trees")?.pop().unwrap_or_default(),
            repos: self.all("SELECT data FROM repos")?.pop().unwrap_or_default(),
        });
        let active: Vec<ThreadId> =
            state.turns.values().filter(|turn| turn.state.is_active()).map(|turn| turn.thread).collect();
        // A workflow goes on in the background.
        let busy = state.threads.values().filter(|it| !it.background.is_empty()).map(|it| it.id);
        let active: BTreeSet<_> = active.into_iter().chain(busy).collect();
        for thread in active {
            for item in self.items(thread)? {
                state.apply(&Event::Item(item));
            }
        }
        Ok(state)
    }

    /// The sequence number of the first command's result, if this command was already stored.
    pub fn receipt(&self, id: CommandId, command: &Command) -> Result<Option<u64>> {
        let found: Option<(String, u64)> = self
            .db
            .prepare_cached("SELECT body, seq FROM receipts WHERE command = ?1")?
            .query_row([id.to_string()], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?;
        match found {
            Some((body, _)) if body != serde_json::to_string(command)? => Err(StoreError::DifferentCommand),
            found => Ok(found.map(|(_, seq)| seq)),
        }
    }

    /// Stores a decision. Returns the number of its last event and the effects to carry out now.
    pub fn commit(
        &mut self,
        now: Time,
        command: Option<(CommandId, &Command)>,
        decision: &Decision,
    ) -> Result<(u64, Vec<Pending>)> {
        let tx = self.db.transaction()?;
        for event in &decision.events {
            write(&tx, event)?;
            tx.prepare_cached("INSERT INTO events (data) VALUES (?1)")?.execute([json(event)?])?;
        }
        let seq = last_seq(&tx)?;
        tx.prepare_cached("DELETE FROM events WHERE seq <= ?1")?
            .execute([seq.saturating_sub(EVENT_WINDOW)])?;
        if let Some((id, command)) = command {
            tx.prepare_cached("DELETE FROM receipts WHERE at < ?1")?
                .execute([now.saturating_sub(RECEIPT_TIME)])?;
            tx.prepare_cached("INSERT INTO receipts (command, body, seq, at) VALUES (?1, ?2, ?3, ?4)")?
                .execute(params![id.to_string(), json(command)?, seq, now])?;
        }
        let mut pending = Vec::new();
        for effect in &decision.effects {
            tx.prepare_cached("INSERT INTO outbox (effect, state, at) VALUES (?1, 'pending', ?2)")?
                .execute(params![json(effect)?, now])?;
            pending.push(Pending { id: tx.last_insert_rowid(), effect: effect.clone() });
        }
        tx.commit()?;
        Ok((seq, pending))
    }

    /// The effect was carried out; nothing has to be remembered about it.
    pub fn done(&self, effect: i64) -> Result<()> {
        self.db.prepare_cached("DELETE FROM outbox WHERE id = ?1")?.execute([effect])?;
        Ok(())
    }

    /// Effects the last process stored but did not confirm. Nobody knows whether they happened, so they are
    /// handed out once, to be shown or compared, and never repeated.
    pub fn take_unclear(&mut self) -> Result<Vec<Pending>> {
        let tx = self.db.transaction()?;
        let rows: Vec<(i64, String)> = tx
            .prepare("SELECT id, effect FROM outbox WHERE state = 'pending' ORDER BY id")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        tx.execute("UPDATE outbox SET state = 'unclear' WHERE state = 'pending'", [])?;
        tx.commit()?;
        rows.into_iter()
            .map(|(id, effect)| Ok(Pending { id, effect: serde_json::from_str(&effect)? }))
            .collect()
    }

    pub fn last_seq(&self) -> Result<u64> {
        last_seq(&self.db)
    }

    /// The events after `after`, or `None` if some of them are gone and the client needs a snapshot.
    pub fn events_after(&self, after: u64) -> Result<Option<Vec<(u64, Event)>>> {
        let last = self.last_seq()?;
        let first: Option<u64> = self.db.query_row("SELECT min(seq) FROM events", [], |row| row.get(0))?;
        if after > last || first.is_some_and(|first| after + 1 < first) || (first.is_none() && after < last) {
            return Ok(None);
        }
        let mut query = self.db.prepare_cached("SELECT seq, data FROM events WHERE seq > ?1 ORDER BY seq")?;
        let rows = query.query_map([after], |row| Ok((row.get(0)?, row.get::<_, String>(1)?)))?;
        let mut events = Vec::new();
        for row in rows {
            let (seq, data) = row?;
            events.push((seq, serde_json::from_str(&data)?));
        }
        Ok(Some(events))
    }

    pub fn conversation(&self, thread: ThreadId) -> Result<Conversation> {
        let turns: Vec<Turn> =
            self.of_thread("SELECT data FROM turns WHERE thread = ?1 AND cut = 0 ORDER BY position", thread)?;
        Ok(Conversation { seq: self.last_seq()?, turns, items: self.items(thread)? })
    }

    /// Where everything is that a message has, sent or waiting.
    pub fn attachments(&self) -> Result<HashSet<String>> {
        let items: Vec<Item> = self.all("SELECT data FROM items WHERE data LIKE '%\"attachments\":[%'")?;
        let threads: Vec<Thread> =
            self.all("SELECT data FROM threads WHERE data LIKE '%\"attachments\":[%'")?;
        let sent = items.into_iter().filter_map(|it| match it.kind {
            ItemKind::User { attachments, .. } => Some(attachments),
            _ => None,
        });
        let pages: Vec<Item> = self.all("SELECT data FROM items WHERE data LIKE '%\"kind\":\"page\"%'")?;
        let pages = pages.into_iter().filter_map(|it| match it.kind {
            ItemKind::Page(page) => Some(page.path),
            _ => None,
        });
        let waiting = threads.into_iter().flat_map(|it| it.queue).map(|it| it.attachments);
        Ok(sent.chain(waiting).flatten().map(|it| it.path).chain(pages).collect())
    }

    fn items(&self, thread: ThreadId) -> Result<Vec<Item>> {
        self.of_thread("SELECT data FROM items WHERE thread = ?1 ORDER BY position", thread)
    }

    fn all<T: DeserializeOwned>(&self, query: &str) -> Result<Vec<T>> {
        read(self.db.prepare(query)?.query_map([], |row| row.get(0))?)
    }

    fn of_thread<T: DeserializeOwned>(&self, query: &str, thread: ThreadId) -> Result<Vec<T>> {
        read(self.db.prepare_cached(query)?.query_map([thread.to_string()], |row| row.get(0))?)
    }
}

/// The schema of the database, if opening it would change that.
pub fn outdated(path: &Path) -> Result<Option<usize>> {
    if !path.is_file() {
        return Ok(None);
    }
    let found: usize = reading(path)?.pragma_query_value(None, "user_version", |row| row.get(0))?;
    Ok((1..MIGRATIONS.len()).contains(&found).then_some(found))
}

/// Writes a consistent, checked copy to a new file, also while the store is in use. Nobody has to wait for it, and
/// until it is whole, it has another name.
pub fn back_up(path: &Path, copy: &Path) -> Result<()> {
    let part = copy.with_extension("part");
    let _ = std::fs::remove_file(&part);
    let written = write_copy(path, &part).and_then(|()| Ok(std::fs::rename(&part, copy)?));
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written
}

/// Whether a copy is whole, and this version can read it. Leaves it as it is.
pub fn is_usable(copy: &Path) -> bool {
    let schema = |db: &Connection| db.pragma_query_value(None, "user_version", |row| row.get::<_, usize>(0));
    reading(copy).is_ok_and(|db| {
        check(&db).is_ok() && schema(&db).is_ok_and(|it| (1..=MIGRATIONS.len()).contains(&it))
    })
}

fn write_copy(path: &Path, part: &Path) -> Result<()> {
    let mut copy = Connection::open(part)?;
    let source = reading(path)?;
    let pause = std::time::Duration::from_millis(1);
    rusqlite::backup::Backup::new(&source, &mut copy)?.run_to_completion(1000, pause, None)?;
    // It is a single file then, which can be moved.
    copy.pragma_update(None, "journal_mode", "DELETE")?;
    check(&copy)
}

fn reading(path: &Path) -> Result<Connection> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(db)
}

/// A message or an answer in which something was found.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub thread: ThreadId,
    pub item: ItemId,
    pub text: String,
    /// Whether the user wrote it.
    pub own: bool,
}

/// The latest `most` messages and answers with all of the words, however they are capitalized, and whether
/// there are more. At most `each` come from the same thread.
///
/// It only reads, with a connection of its own, so nobody has to wait for it.
pub fn search(
    path: &Path,
    words: &[String],
    among: Option<&[ThreadId]>,
    most: usize,
    each: usize,
) -> Result<(Vec<Hit>, bool)> {
    let among: Option<HashSet<String>> = among.map(|it| it.iter().map(ToString::to_string).collect());
    let words: Vec<String> = words.iter().map(|it| it.to_lowercase()).collect();
    if words.is_empty() {
        return Ok((Vec::new(), false));
    }
    let db = reading(path)?;
    let mut query = db.prepare(
        "SELECT thread, id, data ->> 'text', data ->> 'kind' = 'user' FROM items
         WHERE data ->> 'kind' IN ('user', 'text') ORDER BY position DESC",
    )?;
    let mut rows = query.query([])?;
    let (mut hits, mut cut) = (Vec::new(), false);
    let mut of_thread: HashMap<String, usize> = HashMap::new();
    while let Some(row) = rows.next()? {
        let thread: String = row.get(0)?;
        if among.as_ref().is_some_and(|it| !it.contains(&thread)) {
            continue;
        }
        let text: String = row.get(2)?;
        let lower = text.to_lowercase();
        if !words.iter().all(|it| lower.contains(it.as_str())) {
            continue;
        }
        let known = of_thread.entry(thread.clone()).or_default();
        *known += 1;
        if *known > each {
            cut = true;
            continue;
        }
        if hits.len() == most {
            return Ok((hits, true));
        }
        let id: String = row.get(1)?;
        hits.push(Hit { thread: parsed(&thread)?, item: parsed(&id)?, text, own: row.get(3)? });
    }
    Ok((hits, cut))
}

/// The turns that began at `since` or later and say what they used, the oldest first.
///
/// It only reads, with a connection of its own, like [`search`].
pub fn spent(path: &Path, since: Time) -> Result<Vec<Turn>> {
    let db = reading(path)?;
    let mut query = db.prepare(
        "SELECT data FROM turns
         WHERE data ->> 'started' >= ?1 AND data ->> 'usage' IS NOT NULL ORDER BY position",
    )?;
    let since = i64::try_from(since).unwrap_or(i64::MAX);
    let mut turns: Vec<Turn> = read(query.query_map([since], |row| row.get(0))?)?;
    // A thread that goes on from another one begins with copies, which cost nothing.
    let used = |it: &Usage| it.cost.is_some() || it.input + it.output + it.cache_read + it.cache_write > 0;
    turns.retain(|it| it.usage.as_ref().is_some_and(used));
    Ok(turns)
}

/// The account and the model of every thread.
pub fn agents(path: &Path) -> Result<HashMap<ThreadId, (String, Option<String>)>> {
    let db = reading(path)?;
    let mut query = db.prepare("SELECT id, data ->> 'account', data ->> 'model' FROM threads")?;
    let mut agents = HashMap::new();
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let account: Option<String> = row.get(1)?;
        agents.insert(parsed(&row.get::<_, String>(0)?)?, (account.unwrap_or_default(), row.get(2)?));
    }
    Ok(agents)
}

/// The providers' ids of all conversations that threads had, also those that were taken back, and since when they
/// are Crucible's: from their beginning, unless the thread was brought in.
pub fn natives(path: &Path) -> Result<HashMap<String, Time>> {
    let db = reading(path)?;
    let mut query = db.prepare(
        "SELECT data ->> 'native', coalesce(data ->> 'brought', 0) FROM threads
         WHERE data ->> 'native' IS NOT NULL
         UNION SELECT turns.data ->> '$.at.native', coalesce(threads.data ->> 'brought', 0)
         FROM turns LEFT JOIN threads ON threads.id = turns.thread
         WHERE turns.data ->> '$.at.native' IS NOT NULL",
    )?;
    let natives =
        query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    Ok(natives)
}

/// An id as it is in a column.
fn parsed<T: DeserializeOwned>(id: &str) -> Result<T> {
    Ok(serde_json::from_value(id.into())?)
}

fn check(db: &Connection) -> Result<()> {
    let verdict: String = db.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    if verdict == "ok" { Ok(()) } else { Err(StoreError::Damaged(verdict)) }
}

fn read<T: DeserializeOwned>(rows: impl Iterator<Item = rusqlite::Result<String>>) -> Result<Vec<T>> {
    rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
}

fn json(value: &impl Serialize) -> Result<String> {
    Ok(serde_json::to_string(value)?)
}

/// The highest number ever given out, also when the events themselves are gone.
fn last_seq(db: &Connection) -> Result<u64> {
    let seq = db
        .prepare_cached("SELECT seq FROM sqlite_sequence WHERE name = 'events'")?
        .query_row([], |row| row.get(0))
        .optional()?;
    Ok(seq.unwrap_or(0))
}

fn write(tx: &Transaction<'_>, event: &Event) -> Result<()> {
    match event {
        Event::Project(project) => upsert(tx, "projects", &project.id.to_string(), project),
        Event::ProjectRemoved(project) => delete(tx, "projects", &project.to_string()),
        Event::Terms(terms) => upsert(tx, "terms", "all", terms),
        Event::Defaults(defaults) => upsert(tx, "defaults", "all", defaults),
        Event::Trees(trees) => upsert(tx, "trees", "all", trees),
        Event::Repos(repos) => upsert(tx, "repos", "all", repos),
        Event::Thread(thread) => upsert(tx, "threads", &thread.id.to_string(), thread),
        Event::ThreadRemoved(thread) => forget(tx, &thread.to_string()),
        Event::Turn(turn) => upsert_in_thread(tx, "turns", &turn.id.to_string(), turn.thread, turn),
        Event::Item(item) => upsert_in_thread(tx, "items", &item.id.to_string(), item.thread, item),
        Event::Append { item, text, .. } => {
            let data: Option<String> = tx
                .prepare_cached("SELECT data FROM items WHERE id = ?1")?
                .query_row([item.to_string()], |row| row.get(0))
                .optional()?;
            let Some(data) = data else { return Ok(()) };
            let mut record: Item = serde_json::from_str(&data)?;
            if record.kind != ItemKind::Unknown {
                crucible_core::append(&mut record.kind, text);
                tx.prepare_cached("UPDATE items SET data = ?2 WHERE id = ?1")?
                    .execute(params![item.to_string(), json(&record)?])?;
            }
            Ok(())
        }
        Event::Cut { thread, turn } => {
            let (thread, turn) = (thread.to_string(), turn.to_string());
            tx.prepare_cached(
                "UPDATE turns SET cut = 1 WHERE thread = ?1
                 AND position >= (SELECT position FROM turns WHERE id = ?2 AND thread = ?1)",
            )?
            .execute([&thread, &turn])?;
            tx.prepare_cached(
                "DELETE FROM items WHERE thread = ?1
                 AND data ->> 'turn' IN (SELECT id FROM turns WHERE thread = ?1 AND cut = 1)",
            )?
            .execute([&thread])?;
            Ok(())
        }
        Event::RequestOpened(request) => upsert(tx, "requests", &request.id.to_string(), request),
        Event::RequestClosed { request, .. } => delete(tx, "requests", &request.to_string()),
    }
}

/// Nothing that was said there stays, also not in what is only kept for a while. What it used stays counted.
fn forget(tx: &Transaction<'_>, thread: &str) -> Result<()> {
    for sql in [
        "DELETE FROM threads WHERE id = ?1",
        "DELETE FROM items WHERE thread = ?1",
        "UPDATE turns SET cut = 1 WHERE thread = ?1",
        "DELETE FROM requests WHERE data ->> 'thread' = ?1",
        "DELETE FROM events WHERE data ->> '$.data.thread' = ?1 OR data ->> '$.data.id' = ?1",
        "DELETE FROM receipts WHERE body ->> '$.data.thread' = ?1",
    ] {
        tx.prepare_cached(sql)?.execute([thread])?;
    }
    Ok(())
}

fn upsert(tx: &Transaction<'_>, table: &str, id: &str, record: &impl Serialize) -> Result<()> {
    let sql =
        format!("INSERT INTO {table} (id, data) VALUES (?1, ?2) ON CONFLICT (id) DO UPDATE SET data = ?2");
    tx.prepare_cached(&sql)?.execute(params![id, json(record)?])?;
    Ok(())
}

/// Keeps the record's place in its thread.
fn upsert_in_thread(
    tx: &Transaction<'_>,
    table: &str,
    id: &str,
    thread: ThreadId,
    record: &impl Serialize,
) -> Result<()> {
    let sql = format!(
        "INSERT INTO {table} (id, thread, data) VALUES (?1, ?2, ?3) ON CONFLICT (id) DO UPDATE SET data = ?3"
    );
    tx.prepare_cached(&sql)?.execute(params![id, thread.to_string(), json(record)?])?;
    Ok(())
}

fn delete(tx: &Transaction<'_>, table: &str, id: &str) -> Result<()> {
    tx.prepare_cached(&format!("DELETE FROM {table} WHERE id = ?1"))?.execute([id])?;
    Ok(())
}

#[cfg(test)]
mod tests;
