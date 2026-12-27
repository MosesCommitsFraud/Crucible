//! What agents did here before Crucible: the folders they worked in, and their conversations, which can go on as
//! threads. All of it is only read, and only once the user asks for it.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crucible_agent::history::{History, is_packed};
use crucible_agent::past::{self, Past};
use crucible_proto::{
    Account, AgentSession, Item, ItemId, ItemKind, Mode, ProjectId, Thread, ThreadId, ThreadState, Time,
    Turn, TurnId, TurnState, UNTOLD, omitted,
};

use crate::elsewhere::conversations;

/// Older ones stay where they are. Their programs know them still.
pub const RECENT: Time = 30 * 24 * 3_600_000;
/// Of one project. Whoever has more of them does not want to go on with all.
const MOST: usize = 100;

/// An account whose program keeps its conversations.
pub struct Source {
    pub account: Account,
    pub history: History,
}

/// A conversation of the user, of which only the beginning was read.
pub struct Found {
    pub source: usize,
    pub path: PathBuf,
    pub folder: PathBuf,
    /// When something was last said in it.
    pub changed: Time,
    native: String,
}

/// One that became a thread, with everything in it.
pub struct Story {
    pub thread: Thread,
    pub turns: Vec<Turn>,
    pub items: Vec<Item>,
}

/// The conversations since then, the latest first and each once. Those in `own` are Crucible's already.
pub fn found(sources: &[Source], own: &HashMap<String, Time>, since: Time) -> Vec<Found> {
    let mut all = Vec::new();
    for (source, of) in sources.iter().enumerate() {
        let Some(teller) = of.history.teller else { continue };
        let mut files = Vec::new();
        of.history.folders.iter().for_each(|it| conversations(it, &mut files));
        // Only what was used is read out of these.
        files.retain(|(path, _)| !is_packed(path));
        for (path, about) in files {
            let changed = about.modified().ok().and_then(|it| it.duration_since(UNIX_EPOCH).ok());
            let changed = changed.map_or(0, |it| it.as_millis() as Time);
            if changed < since {
                continue;
            }
            // Its program may have removed it meanwhile.
            let Ok(past) = past::glance(&path, &mut *teller()) else { continue };
            let native = named(&path).or(past.native);
            if let (Some(folder), Some(native), false) = (past.folder, native, past.inner)
                && !own.contains_key(&native)
            {
                let folder = folder.components().collect();
                all.push(Found { source, path, folder, changed, native });
            }
        }
    }
    all.sort_by_key(|it| std::cmp::Reverse(it.changed));
    let mut seen = HashSet::new();
    all.retain(|it| seen.insert((it.source, it.native.clone())));
    all
}

/// Where a file has the name of its conversation, the program finds it by that. What is written in it may be the
/// name of the one it went on from.
fn named(path: &Path) -> Option<String> {
    let name = path.file_stem()?.to_str()?;
    let parts = name.split('-').map(str::len);
    let id = parts.eq([8, 4, 4, 4, 12]) && name.bytes().all(|it| it == b'-' || it.is_ascii_hexdigit());
    id.then(|| name.to_owned())
}

/// The conversations that took place in this folder, and how many of them could not be read.
pub fn stories(
    sources: &[Source],
    own: &HashMap<String, Time>,
    (project, root): (ProjectId, &Path),
    now: Time,
) -> (Vec<Story>, u32) {
    let root: PathBuf = root.components().collect();
    let (mut stories, mut failed) = (Vec::new(), 0);
    let here =
        found(sources, own, now.saturating_sub(RECENT)).into_iter().filter(|it| same(&it.folder, &root));
    for it in here.take(MOST) {
        let of = &sources[it.source];
        let Some(teller) = of.history.teller else { continue };
        match past::whole(&it.path, &mut *teller()) {
            Ok(past) => {
                let past = Past { native: Some(it.native), ..past };
                if past.is_whole() {
                    stories.push(story(&of.account, past, project, &root, now));
                }
            }
            Err(error) => {
                log::warn!("a conversation could not be brought in: {error}");
                failed += 1;
            }
        }
    }
    (stories, failed)
}

/// Whether both mean the same folder, as far as their names say so.
pub fn same(one: &Path, other: &Path) -> bool {
    let small = |it: &Path| it.to_string_lossy().to_lowercase();
    one == other || cfg!(windows) && small(one) == small(other)
}

/// A session that the user picked, which is there to go on with at once.
pub fn picked(
    account: &Account,
    session: AgentSession,
    past: Past,
    (project, root): (ProjectId, &Path),
    now: Time,
) -> Story {
    let title = session.title.or(past.title);
    let past = Past { native: Some(session.session), title, ..past };
    let silent = past.said.is_empty();
    let mut story = story(account, past, project, root, now);
    let thread = &mut story.thread;
    (thread.state, thread.settled) = (ThreadState::Active, None);
    thread.updated = session.changed.unwrap_or(now);
    if silent {
        thread.created = thread.updated;
        let turn = over(thread.id, thread.updated, true);
        let (id, thread, kind) = (ItemId::new(), thread.id, ItemKind::Notice { text: UNTOLD.into() });
        story.items.push(Item { id, thread, turn: turn.id, started: None, ended: None, kind });
        story.turns.push(turn);
    }
    story
}

/// A turn from before.
fn over(thread: ThreadId, at: Time, on_its_own: bool) -> Turn {
    Turn {
        id: TurnId::new(),
        thread,
        state: TurnState::Finished,
        started: at,
        ended: Some(at),
        usage: None,
        error: None,
        on_its_own,
        shared: false,
        compacts: false,
        fresh: false,
        using: None,
        at: None,
    }
}

fn story(account: &Account, past: Past, project: ProjectId, root: &Path, now: Time) -> Story {
    let id = ThreadId::new();
    let (first, last) = (past.said.first().map_or(now, |it| it.at), past.said.last().map_or(now, |it| it.at));
    let (mut turns, mut items): (Vec<Turn>, Vec<Item>) = (Vec::new(), Vec::new());
    let mut answered = false;
    for (at, said) in past.said.into_iter().enumerate() {
        // What the user adds before there is an answer belongs to the same turn.
        if turns.is_empty() || said.user && answered {
            answered = false;
            turns.push(over(id, said.at, !said.user));
        }
        let Some(turn) = turns.last_mut() else { continue };
        turn.ended = Some(said.at.max(turn.started));
        answered |= !said.user;
        let turn = turn.id;
        let item = |kind| Item { id: ItemId::new(), thread: id, turn, started: None, ended: None, kind };
        items.push(item(match said.user {
            true => ItemKind::User { text: said.text, attachments: Vec::new() },
            false => ItemKind::Text { text: said.text },
        }));
        if at == 0 && past.omitted > 0 {
            items.push(item(ItemKind::Notice { text: omitted(past.omitted) }));
        }
    }
    let known = |model: &String| account.models.iter().any(|it| it.id == *model);
    let thread = Thread {
        id,
        project: Some(project),
        title: past.title.unwrap_or_default(),
        account: account.id.clone(),
        model: past.model.filter(known),
        effort: None,
        extras: Default::default(),
        mode: Mode::default(),
        workdir: root.to_string_lossy().into_owned(),
        branch: None,
        base: None,
        origin: None,
        remote: None,
        state: ThreadState::Settled,
        pinned: false,
        links: Vec::new(),
        watching: None,
        snoozed_until: None,
        resumes: None,
        stays: false,
        revived: None,
        settled: Some(now),
        restored: false,
        moved: false,
        kept: Vec::new(),
        unread: false,
        queue: Vec::new(),
        background: Vec::new(),
        goal: None,
        native: past.native,
        from: None,
        rewound: None,
        side: None,
        ahead: false,
        gone: None,
        forked: None,
        merged: Vec::new(),
        came: None,
        ran_on: None,
        brought: Some(now),
        work_on: None,
        onward: None,
        was_away: false,
        lost: false,
        dropped: Vec::new(),
        generation: 0,
        created: first,
        updated: last,
    };
    Story { thread, turns, items }
}

#[cfg(test)]
mod tests {
    use crucible_agent::past::Teller;

    use super::*;

    /// `folder` first, then what was said, the user's with a `>`.
    struct Plain;

    impl Teller for Plain {
        fn read(&mut self, line: &str, past: &mut Past) {
            let line = line.trim_end();
            match (line.strip_prefix("in "), line.strip_prefix("> ")) {
                (Some(folder), _) => {
                    past.folder = Some(folder.into());
                }
                (_, Some(asked)) => {
                    past.title.get_or_insert_with(|| asked.to_owned());
                    past.say(true, asked, 10 + past.said.len() as Time);
                }
                _ => past.say(false, line, 10 + past.said.len() as Time),
            }
        }
    }

    fn source(folder: &Path) -> Source {
        let history = History {
            folders: vec![folder.to_owned()],
            reader: || unreachable!("nothing here is about use"),
            price: std::sync::Arc::new(|_| None),
            teller: Some(|| Box::new(Plain)),
        };
        Source { account: Account { id: "one".into(), ..Account::default() }, history }
    }

    #[test]
    fn conversations_of_the_folder_become_settled_threads() {
        let dir = tempfile::tempdir().unwrap();
        let (records, root) = (dir.path().join("records"), dir.path().join("idea"));
        std::fs::create_dir_all(records.join("deep")).unwrap();
        let write = |name: &str, text: String| std::fs::write(records.join(name), text).unwrap();
        let here = root.display();
        let id = "0a1b2c3d-0000-4000-8000-0123456789ab";
        write(
            &format!("deep/{id}.jsonl"),
            format!("in {here}\n> Fix it\n> please\nDone.\n> Thanks\nSure.\n"),
        );
        write("asked.jsonl", format!("in {here}\n> Nobody answered\n"));
        write("other.jsonl", format!("in {here}2\n> Elsewhere\nYes.\n"));
        let sources = [source(&records)];
        let project = ProjectId::new();
        let now = crucible_agent::now();
        let bring = |own: &HashMap<String, Time>| stories(&sources, own, (project, &root), now);

        let (stories, failed) = bring(&HashMap::new());
        let [story] = &stories[..] else { panic!("{} threads", stories.len()) };
        assert_eq!(failed, 0);
        let thread = &story.thread;
        assert_eq!((thread.native.as_deref(), &*thread.title), (Some(id), "Fix it"));
        assert_eq!(
            (thread.state, thread.project, thread.brought),
            (ThreadState::Settled, Some(project), Some(now))
        );
        assert_eq!((thread.created, thread.updated), (10, 14));
        assert_eq!(
            story.turns.iter().map(|it| (it.started, it.ended)).collect::<Vec<_>>(),
            [(10, Some(12)), (13, Some(14)),]
        );
        let of = |turn: usize| story.items.iter().filter(|it| it.turn == story.turns[turn].id).count();
        assert_eq!((of(0), of(1)), (3, 2));

        // It is there already.
        assert!(bring(&HashMap::from([(id.to_owned(), 0)])).0.is_empty());
    }

    #[test]
    fn only_an_id_in_the_name_of_a_file_is_the_conversations() {
        assert!(named(Path::new("/a/0a1b2c3d-0000-4000-8000-0123456789ab.jsonl")).is_some());
        assert!(named(Path::new("/a/rollout-2026-12-20T10-00-00-0a1b2c3d.jsonl")).is_none());
        assert!(named(Path::new("/a/agent-long-name-with-parts.jsonl")).is_none());
    }
}
