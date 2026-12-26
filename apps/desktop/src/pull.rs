//! The pull request of the open thread's branch, beside its title.

use crucible_kit::Look;
use crucible_proto::{Checks, Failure, Pull, PullState, ThreadId, Time};
use crucible_theme::icons;
use rune::{Color, El, Icon, icon};

use crate::app::App;
use crate::beyond::Side;
use crate::commit::{Did, Step};

/// How often it is asked again while the thread is open. Each time asks a server.
pub const AGAIN: Time = 60_000;
/// Of how many threads they are kept.
const MOST: usize = 500;

impl App {
    /// Asks the forge, through the daemon, about the open thread's branch.
    pub fn look_at_pull(&self) {
        if let (Some(thread), Some(link)) = (self.spot(), &self.link) {
            link.pull(thread);
        }
    }

    /// Shows the pull request of a thread that was just opened as it was last seen, until the forge has answered.
    pub fn recall_pull(&mut self, thread: ThreadId) {
        if self.is_beyond() {
            return;
        }
        if let Some(pull) = self.list.pulls.get(&thread) {
            (self.pull, self.no_pull) = (Some((thread, pull.clone())), None);
            self.look_into_pull();
        }
    }

    pub fn pulled(&mut self, thread: ThreadId, pull: Option<Pull>, missing: bool) {
        match &pull {
            // The list shows what came of the thread's own branch.
            _ if self.is_beyond() => {}
            Some(pull) => _ = self.list.pulls.insert(thread, pull.clone()),
            // What was not found because nobody could ask says nothing.
            None if missing => _ = self.list.pulls.remove(&thread),
            None => {}
        }
        // Where nobody could be asked, what was seen last still says more than nothing.
        let unheard = pull.is_none() && !missing && self.pull.as_ref().is_some_and(|it| it.0 == thread);
        if self.open == Some(thread) && !unheard {
            self.pull = pull.map(|it| (thread, it));
            self.no_pull = missing.then_some(thread);
            self.offer_beside();
            self.look_into_pull();
        }
    }

    /// What the next window goes on with, as only an open thread's is asked about.
    pub fn seen_pulls(&self) -> Vec<(ThreadId, Pull)> {
        let seen = self.list.pulls.iter().map(|(thread, pull)| (*thread, pull.clone()));
        let mut seen: Vec<_> = seen.collect();
        seen.sort_by_key(|(thread, pull)| (std::cmp::Reverse(pull.updated), *thread));
        seen.truncate(MOST);
        seen
    }

    /// Opening, merging or making one ready ended.
    pub fn acted_on_pull(&mut self, thread: ThreadId, result: Result<Option<Pull>, Failure>) {
        let here = self.open == Some(thread);
        let now = (self.clock)();
        if here && let Some(leaving) = &mut self.leaving {
            let ended = leaving.doing.take().map(|it| it.step);
            if result.is_ok() {
                leaving.pull = None;
                leaving.merging = None;
                leaving.did = (ended == Some(Step::Open)).then_some((Did::Opened, now));
            }
        }
        match result {
            Ok(pull) => {
                // Without an answer it is asked again, as if nothing was said.
                if pull.is_some() {
                    self.pulled(thread, pull, false);
                } else {
                    self.look_at_pull();
                }
            }
            Err(problem) => self.problem = Some(problem),
        }
        if here {
            // It was pushed for that.
            self.look_at_front();
        }
    }

    /// The repository that something is asked about, which is the thread's own otherwise.
    pub fn side_in_front(&self) -> Side<'_> {
        self.side(self.front())
    }

    pub fn can_open_pull(&self) -> bool {
        self.side_in_front().can_open_pull()
    }

    /// The pull request of the open thread, if it can still be merged.
    pub fn unmerged_pull(&self) -> Option<&Pull> {
        self.side_in_front().unmerged_pull()
    }

    /// The pull request of the open thread, as it was last seen.
    pub fn shown_pull(&self) -> Option<&Pull> {
        self.side_in_front().pull
    }
}

impl<'a> Side<'a> {
    /// Whether the branch has commits for another one and no pull request with them yet.
    pub fn can_open_pull(self) -> bool {
        let Some(found) = self.leaving.map(|it| &it.found) else { return false };
        let free = self.pull.map_or(self.no_pull, |it| it.state == PullState::Closed);
        free && found.onto.is_some()
            && !found.beyond.is_empty()
            && !found.beyond.iter().any(|it| it.credits_agent)
    }

    pub fn unmerged_pull(self) -> Option<&'a Pull> {
        self.pull.filter(|it| matches!(it.state, PullState::Open | PullState::Draft))
    }

    /// Also while an agent works.
    pub fn can_commit(self) -> bool {
        self.app.open.is_some() && self.leaving.is_some_and(|it| !it.busy())
    }
}

pub fn tone(state: PullState, look: &Look) -> Color {
    let ((dark, alpha), light) = match state {
        PullState::Open => ((0x5ee9b5, 0.9), 0x009966),
        PullState::Draft => ((0x9f9fa9, 0.8), 0x71717b),
        PullState::Merged => ((0xc4b4ff, 0.9), 0x7f22fe),
        PullState::Closed => ((0xffa2a2, 0.9), 0xe7000b),
    };
    if look.theme.dark { Color::srgb(dark).alpha(alpha) } else { Color::srgb(light) }
}

/// Its picture and colour, how its checks went, and all of that in words.
pub fn signs(pull: &Pull, look: &Look) -> Signs {
    signs_of(pull.number, pull.state, pull.checks, look)
}

type Signs = (&'static Icon, Color, Option<El>, String);

pub fn signs_of(number: u64, state: PullState, checks: Checks, look: &Look) -> Signs {
    let (theme, texts) = (&look.theme, look.texts);
    let (glyph, said) = match state {
        PullState::Open => (&icons::GIT_PULL_REQUEST_ARROW, texts.pull_open),
        PullState::Draft => (&icons::GIT_PULL_REQUEST_DRAFT, texts.pull_draft),
        PullState::Merged => (&icons::GIT_MERGE, texts.pull_merged),
        PullState::Closed => (&icons::GIT_PULL_REQUEST_CLOSED, texts.pull_closed),
    };
    // The worst says the most, and the label says all of them.
    let mark = if checks.failed > 0 {
        Some(icon(&icons::X, 12.0).color(theme.error))
    } else if checks.pending > 0 {
        Some(icon(&icons::CIRCLE, 9.0).color(theme.attention))
    } else if checks.passed > 0 {
        Some(icon(&icons::CHECK, 12.0).color(theme.added))
    } else {
        None
    };
    let counted = [
        (checks.failed, texts.checks_failed),
        (checks.pending, texts.checks_pending),
        (checks.passed, texts.checks_passed),
    ];
    let counted = counted.into_iter().filter(|(n, _)| *n > 0).map(|(n, say)| say(n as usize));
    let label = std::iter::once(format!("{} #{number}, {said}", texts.pull_request)).chain(counted);
    let label = label.collect::<Vec<_>>().join(", ");
    (glyph, tone(state, look), mark, label)
}
