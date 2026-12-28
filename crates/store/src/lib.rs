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
    // Messages and answers by all their parts of three letters. What a turn says comes in when it is over, since it
    // is written word by word. It knows no texts, only where they are, so nothing is there twice.
    "CREATE VIRTUAL TABLE said USING fts5(
         text, content='', contentless_delete=1, tokenize='trigram remove_diacritics 1');
     INSERT INTO said (rowid, text) SELECT position, data ->> 'text' FROM items
         WHERE data ->> 'kind' IN ('user', 'text');
     CREATE TRIGGER unsaid AFTER DELETE ON items WHEN old.data ->> 'kind' IN ('user', 'text') BEGIN
         DELETE FROM said WHERE rowid = old.position;
     END;",
    // Without them, every command reads all receipts, and every turn that ends reads its whole thread.
    "CREATE INDEX receipts_by_time ON receipts (at);
     CREATE INDEX items_by_turn ON items (thread, data ->> 'turn');",
];
/// What `auto_vacuum` says if pages can be given back.
const INCREMENTAL: u32 = 2;
/// So many free pages are kept for what comes next, and so many are given back at a time.
const SPARE: u32 = 1000;
/// How many events a reconnecting client can catch up on.
const EVENT_WINDOW: u64 = 20_000;
/// A part of a conversation is full with so many bytes. The item that fills it is still in it, however long it is.
const FULL: usize = 512 * 1024;
/// More than this is not sent again to a client that was away. The state of everything is a fraction of it.
const MOST_MISSED: usize = 4_000_000;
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
        let frees: u32 = db.pragma_query_value(None, "auto_vacuum", |row| row.get(0))?;
        if frees != INCREMENTAL {
            // It takes effect once everything was written anew, which needs as much room again. Without that, the
            // file only stays as large as it once was.
            let rewritten = db.execute_batch("PRAGMA auto_vacuum = INCREMENTAL; VACUUM;");
            if let Err(error) = rewritten {
                log::warn!("the database cannot get smaller: {error}");
            }
        }
        Ok(Self { db })
    }

    /// Gives back some of the room that nothing needs any more. Not all at once, because it holds up everything else.
    pub fn shrink(&self) -> Result<()> {
        let free: u32 = self.db.pragma_query_value(None, "freelist_count", |row| row.get(0))?;
        if free > SPARE {
            let mut query = self.db.prepare(&format!("PRAGMA incremental_vacuum({SPARE})"))?;
            let mut rows = query.query([])?;
            while rows.next()?.is_some() {}
        }
        Ok(())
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
        sort_in(&tx, &decision.events)?;
        let seq = last_seq(&tx)?;
        tx.prepare_cached("DELETE FROM events WHERE seq <= ?1")?
            .execute([seq.saturating_sub(EVENT_WINDOW)])?;
        if let Some((id, command)) = command {
            tx.prepare_cached(OLD_RECEIPTS)?.execute([now.saturating_sub(RECEIPT_TIME)])?;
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
        // They hold the messages of threads that may be deleted later.
        tx.execute("DELETE FROM outbox", [])?;
        tx.commit()?;
        rows.into_iter()
            .map(|(id, effect)| Ok(Pending { id, effect: serde_json::from_str(&effect)? }))
            .collect()
    }

    pub fn last_seq(&self) -> Result<u64> {
        last_seq(&self.db)
    }

    /// The events after `after`, or `None` if the client needs a snapshot: some of them are gone, or they are too
    /// many.
    pub fn events_after(&self, after: u64) -> Result<Option<Vec<(u64, Event)>>> {
        let last = self.last_seq()?;
        let first: Option<u64> = self.db.query_row("SELECT min(seq) FROM events", [], |row| row.get(0))?;
        if after > last || first.is_some_and(|first| after + 1 < first) || (first.is_none() && after < last) {
            return Ok(None);
        }
        let mut query = self.db.prepare_cached("SELECT seq, data FROM events WHERE seq > ?1 ORDER BY seq")?;
        let rows = query.query_map([after], |row| Ok((row.get(0)?, row.get::<_, String>(1)?)))?;
        let (mut events, mut size) = (Vec::new(), 0);
        for row in rows {
            let (seq, data) = row?;
            size += data.len();
            if size > MOST_MISSED {
                return Ok(None);
            }
            events.push((seq, serde_json::from_str(&data)?));
        }
        Ok(Some(events))
    }

    pub fn conversation(&self, thread: ThreadId) -> Result<Conversation> {
        Ok(Conversation {
            seq: self.last_seq()?,
            turns: self.turns(thread)?,
            items: self.items(thread)?,
            ..Conversation::default()
        })
    }

    /// As much of it as fills one part: its end, or what is before a place in it. What makes it long is left out if it
    /// is to be `short`.
    pub fn part(&self, thread: ThreadId, before: Option<u64>, short: bool) -> Result<Conversation> {
        let turns = if before.is_none() { self.turns(thread)? } else { Vec::new() };
        let mut part = Conversation { seq: self.last_seq()?, turns, ..Conversation::default() };
        let before = before.and_then(|it| i64::try_from(it).ok()).unwrap_or(i64::MAX);
        let mut query = self.db.prepare_cached(
            "SELECT position, data FROM items WHERE thread = ?1 AND position < ?2 ORDER BY position DESC",
        )?;
        let mut rows = query.query(params![thread.to_string(), before])?;
        let (mut size, mut first) = (0, 0);
        while let Some(row) = rows.next()? {
            if size >= FULL {
                part.earlier = Some(first);
                break;
            }
            first = row.get(0)?;
            let data: String = row.get(1)?;
            let mut item: Item = serde_json::from_str(&data)?;
            let mut length = data.len();
            if short && let Some(whole) = crucible_core::shorten_item(&mut item) {
                length = json(&item)?.len();
                part.left_out.insert(item.id, whole);
            }
            size += length;
            part.items.push(item);
        }
        part.items.reverse();
        Ok(part)
    }

    /// One of the items of a thread.
    pub fn item(&self, thread: ThreadId, item: ItemId) -> Result<Option<Item>> {
        let mut query = self.db.prepare_cached("SELECT data FROM items WHERE id = ?1 AND thread = ?2")?;
        let data = query.query_row([item.to_string(), thread.to_string()], |row| row.get::<_, String>(0));
        Ok(data.optional()?.map(|it| serde_json::from_str(&it)).transpose()?)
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
        let tools: Vec<Item> = self.all("SELECT data FROM items WHERE data LIKE '%\"images\":[%'")?;
        let tools = tools.into_iter().filter_map(|it| match it.kind {
            ItemKind::Tool(tool) => Some(tool.images),
            _ => None,
        });
        let waiting = threads.into_iter().flat_map(|it| it.queue).map(|it| it.attachments);
        Ok(sent.chain(waiting).chain(tools).flatten().map(|it| it.path).chain(pages).collect())
    }

    fn turns(&self, thread: ThreadId) -> Result<Vec<Turn>> {
        self.of_thread("SELECT data FROM turns WHERE thread = ?1 AND cut = 0 ORDER BY position", thread)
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
    let mut source = reading(path)?;
    // All steps read the same state. Without that, the copy begins anew after every commit of somebody else, and
    // never ends while an agent writes.
    let state = source.transaction()?;
    state.query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(()))?;
    let pause = std::time::Duration::from_millis(1);
    rusqlite::backup::Backup::new(&state, &mut copy)?.run_to_completion(1000, pause, None)?;
    drop(state);
    // It is a single file then, which can be moved.
    copy.pragma_update(None, "journal_mode", "DELETE")?;
    check(&copy)
}

fn reading(path: &Path) -> Result<Connection> {
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(db)
}

/// Letters without their accents, as the index of what was said knows them.
const ACCENTED: [(&str, char); 21] = [
    ("àáâãäåāăąǎ", 'a'),
    ("çćĉċč", 'c'),
    ("ď", 'd'),
    ("èéêëēĕėęě", 'e'),
    ("ĝğġģ", 'g'),
    ("ĥ", 'h'),
    ("ìíîïĩīĭį", 'i'),
    ("ĵ", 'j'),
    ("ķ", 'k'),
    ("ĺļľ", 'l'),
    ("ñńņň", 'n'),
    ("òóôõöōŏőơ", 'o'),
    ("ŕŗř", 'r'),
    ("śŝşšș", 's'),
    ("ţťț", 't'),
    ("ùúûüũūŭůűųư", 'u'),
    ("ŵ", 'w'),
    ("ýÿŷ", 'y'),
    ("źżž", 'z'),
    ("ς", 'σ'),
    ("ё", 'е'),
];

/// In lower case and without accents, so that both ways to write a word are the same.
pub fn plain(text: &str) -> String {
    let bare = |letter: char| {
        let known = ACCENTED.iter().find(|it| !letter.is_ascii() && it.0.contains(letter));
        known.map_or(letter, |it| it.1)
    };
    text.to_lowercase().chars().map(bare).collect()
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

/// The latest `most` messages and answers with all of the words, however they are capitalized or accented, and
/// whether there are more. At most `each` come from the same thread.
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
    let words: Vec<String> = words.iter().map(|it| plain(it)).collect();
    if words.is_empty() {
        return Ok((Vec::new(), false));
    }
    let db = reading(path)?;
    let mut found = Found { hits: Vec::new(), cut: false, of_thread: HashMap::new(), among, most, each };
    // The index knows parts of three letters.
    let (long, short): (Vec<_>, Vec<_>) = words.into_iter().partition(|it| it.chars().count() >= 3);
    if long.is_empty() {
        let all = "SELECT thread, id, data ->> 'text', data ->> 'kind' = 'user' FROM items
            WHERE data ->> 'kind' IN ('user', 'text') ORDER BY position DESC";
        found.take(db.prepare(all)?.query([])?, &short)?;
        return Ok((found.hits, found.cut));
    }
    // What is being said right now is not in it yet.
    let now = "SELECT thread, id, data ->> 'text', data ->> 'kind' = 'user' FROM items
        WHERE thread IN (SELECT thread FROM turns
            WHERE data ->> 'state' IN ('starting', 'running', 'waiting', 'stopping'))
        AND data ->> 'kind' IN ('user', 'text')
        AND NOT EXISTS (SELECT 1 FROM said_docsize WHERE id = position) ORDER BY position DESC";
    let both: Vec<String> = long.iter().chain(&short).cloned().collect();
    if found.take(db.prepare(now)?.query([])?, &both)? {
        let words: Vec<_> = long.iter().map(|it| format!("\"{}\"", it.replace('"', "\"\""))).collect();
        let sorted = "SELECT thread, id, data ->> 'text', data ->> 'kind' = 'user' FROM said
            JOIN items ON position = said.rowid WHERE said MATCH ?1 ORDER BY said.rowid DESC";
        found.take(db.prepare(sorted)?.query([words.join(" ")])?, &short)?;
    }
    Ok((found.hits, found.cut))
}

struct Found {
    hits: Vec<Hit>,
    /// Whether there are more.
    cut: bool,
    of_thread: HashMap<String, usize>,
    among: Option<HashSet<String>>,
    most: usize,
    each: usize,
}

impl Found {
    /// Takes the rows with all of these words, and says whether there is room for more.
    fn take(&mut self, mut rows: rusqlite::Rows<'_>, words: &[String]) -> Result<bool> {
        while let Some(row) = rows.next()? {
            let thread: String = row.get(0)?;
            if self.among.as_ref().is_some_and(|it| !it.contains(&thread)) {
                continue;
            }
            let text: String = row.get(2)?;
            if !words.is_empty() {
                let lower = plain(&text);
                if !words.iter().all(|it| lower.contains(it.as_str())) {
                    continue;
                }
            }
            let known = self.of_thread.entry(thread.clone()).or_default();
            *known += 1;
            if *known > self.each {
                self.cut = true;
                continue;
            }
            if self.hits.len() == self.most {
                self.cut = true;
                return Ok(false);
            }
            let id: String = row.get(1)?;
            let hit = Hit { thread: parsed(&thread)?, item: parsed(&id)?, text, own: row.get(3)? };
            self.hits.push(hit);
        }
        Ok(true)
    }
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

/// The commands that have to do with Cargo, with who ran them and when, the oldest first.
///
/// It only reads, with a connection of its own, like [`search`].
pub fn cargo_commands(path: &Path) -> Result<Vec<(ThreadId, Time, String)>> {
    let db = reading(path)?;
    // Old ones do not say when they began.
    let mut query = db.prepare(
        "SELECT thread, coalesce(data ->> 'started', 0), data ->> '$.input.command' FROM items
         WHERE (instr(data, 'cargo') > 0 OR instr(data, 'CARGO_TARGET') > 0)
         AND data ->> 'class' = 'command' AND data ->> '$.input.command' IS NOT NULL ORDER BY position",
    )?;
    let mut commands = Vec::new();
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        commands.push((parsed(&row.get::<_, String>(0)?)?, row.get(1)?, row.get(2)?));
    }
    Ok(commands)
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

/// The receipts from before a moment.
const OLD_RECEIPTS: &str = "DELETE FROM receipts WHERE at < ?1";
/// What was said in a turn, unless it is in the index.
const SORT_IN: &str = "INSERT INTO said (rowid, text) SELECT position, data ->> 'text' FROM items
    WHERE thread = ?1 AND data ->> 'turn' = ?2 AND data ->> 'kind' IN ('user', 'text')
    AND NOT EXISTS (SELECT 1 FROM said_docsize WHERE id = position)";

/// Puts what was said in turns that are over into the index.
fn sort_in(tx: &Transaction<'_>, events: &[Event]) -> Result<()> {
    let over = events.iter().filter_map(|it| match it {
        Event::Turn(turn) if !turn.state.is_active() => Some(turn),
        _ => None,
    });
    for turn in over {
        tx.prepare_cached(SORT_IN)?.execute([turn.thread.to_string(), turn.id.to_string()])?;
    }
    Ok(())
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
        Event::Unsaid { item, .. } => delete(tx, "items", &item.to_string()),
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
        "DELETE FROM receipts WHERE body ->> '$.thread' = ?1 OR body ->> '$.id' = ?1",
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
