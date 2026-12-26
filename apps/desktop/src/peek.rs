//! What a pull request or an issue is about whose number the pointer rests on in a text.

use std::time::Duration;

use crucible_kit::{Link, Look};
use crucible_proto::{Issue, LinkKey, LinkedItem, ProjectId, Pull, Time};
use crucible_theme::{font, icons, size};
use rune::{Color, El, Icon, Tx, col, icon, row, text};
use rune_kit::{HoverCard, Placement};

use crate::app::App;
use crate::issue_list::row::{sign, tags};
use crate::overview;
use crate::pull::signs_of;
use crate::pull_list::filters::face;
use crate::way::Board;

/// How long the pointer rests there before the server is asked. Passing over asks for nothing.
const ASK: Time = 60;
/// How long it rests there before the card shows.
const REST: Time = 200;
const WIDE: f32 = 380.0;
/// So many labels are named.
const LABELS: usize = 3;

/// The one the pointer is on.
pub struct Peek {
    /// It may be a pull request or an issue, as long as nobody said which.
    project: ProjectId,
    number: u64,
    kinds: Vec<bool>,
    /// Where its number is in the window.
    at: [f32; 4],
    since: Time,
    /// What is not known here was asked for.
    asked: bool,
    /// It rests there and is shown.
    rests: bool,
}

impl Peek {
    fn keys(&self) -> impl Iterator<Item = LinkKey> {
        let (project, number) = (self.project, self.number);
        self.kinds.iter().map(move |issue| LinkKey { project, issue: *issue, number })
    }
}

impl App {
    /// Whether `#12` in a conversation stands for something, which only a server of repositories gives it.
    pub fn has_numbers(&self) -> bool {
        self.numbered_in().is_some_and(|it| self.home_page(it).is_some())
    }

    /// The project whose texts are in sight.
    fn numbered_in(&self) -> Option<ProjectId> {
        let viewed = match self.board {
            Some(Board::Pulls) => self.pulls.viewing.map(|it| it.0),
            Some(Board::Issues) => self.issues.viewing.map(|it| it.0),
            _ => None,
        };
        viewed.or_else(|| self.project())
    }

    /// Where the pages of a project are, such as `github.com/owner/name`.
    fn home_page(&self, project: ProjectId) -> Option<&str> {
        self.repositories.get(&project)?.as_ref()?.home.as_deref()
    }

    /// The project and the number behind `#12` or `owner/name#12`.
    fn read_number(&self, said: &str) -> Option<(ProjectId, u64)> {
        let (place, number) = said.split_once('#')?;
        let (here, number) = (self.numbered_in()?, number.parse().ok()?);
        if place.is_empty() {
            return Some((here, number));
        }
        let host = self.home_page(here)?.split('/').next()?;
        Some((self.project_at((host, place))?, number))
    }

    /// Which of the two it is, once that is known.
    fn kind_of(&self, project: ProjectId, number: u64) -> Option<LinkKey> {
        let keys = [false, true].map(|issue| LinkKey { project, issue, number });
        keys.into_iter().find(|it| self.peeked(*it).is_some())
    }

    /// The address of what a number stands for. A server that is asked for an issue leads to the pull request too.
    pub fn number_address(&self, said: &str) -> Option<String> {
        if let Some((project, number)) = self.read_number(said) {
            let known = self.kind_of(project, number).and_then(|it| self.peeked(it));
            return match known {
                Some(LinkedItem::Pull(it)) => Some(it.url),
                Some(LinkedItem::Issue(it)) => Some(it.url),
                None => Some(format!("https://{}/issues/{number}", self.home_page(project)?)),
            };
        }
        // No project here has that repository.
        let (place, number) = said.split_once('#')?;
        let host = self.home_page(self.numbered_in()?)?.split('/').next()?;
        Some(format!("https://{host}/{place}/issues/{number}"))
    }

    pub fn follow_number(&mut self, said: &str, tx: &mut Tx) {
        let known = self.read_number(said).and_then(|it| self.kind_of(it.0, it.1));
        match known.filter(|_| !tx.mods().cmd) {
            Some(it) if it.issue => self.visit_issue(it.project, it.number),
            Some(it) if self.settings.opens_pulls => self.visit_pull(it.project, it.number),
            _ => {
                if let Some(address) = self.number_address(said) {
                    self.open_outside(&address, tx);
                }
            }
        }
    }

    /// The pointer is on something that is mentioned, or on nothing any more.
    pub fn hover_link(&mut self, on: Option<(Link, [f32; 4])>, tx: &mut Tx) {
        self.over_link.clone_from(&on);
        self.peek = on.and_then(|(link, at)| self.peek_of(link, at));
        if self.peek.is_some() {
            tx.wake_after(Duration::from_millis(ASK));
        }
    }

    /// Shows one at once.
    #[cfg(any(test, debug_assertions))]
    pub fn peek_at(&mut self, link: Link, at: [f32; 4]) {
        self.peek = self.peek_of(link, at).map(|it| Peek { rests: true, ..it });
    }

    fn peek_of(&self, link: Link, at: [f32; 4]) -> Option<Peek> {
        let (project, number, kinds) = match link {
            Link::Number(said) => {
                let (project, number) = self.read_number(&said)?;
                (project, number, vec![false, true])
            }
            Link::Web(address) => {
                let key = self.link_at(&address)?;
                (key.project, key.number, vec![key.issue])
            }
            Link::File(_) | Link::Thread(_) => return None,
        };
        Some(Peek { project, number, kinds, at, since: (self.clock)(), asked: false, rests: false })
    }

    /// Asks the server about one that is not known, and shows it a little later, when the answer may be there.
    pub fn keep_peek(&mut self, now: Time, tx: &mut Tx) {
        let Some(peek) = self.peek.as_mut().filter(|it| !it.rests) else { return };
        let rested = now.saturating_sub(peek.since);
        peek.rests = rested >= REST;
        let asks = rested >= ASK && !peek.asked;
        peek.asked |= asks;
        if !peek.rests {
            let next = if rested < ASK { ASK } else { REST };
            tx.wake_after(Duration::from_millis(next - rested));
        }
        if asks {
            self.ask_for_peek();
        }
    }

    /// Asks for the next kind it may be.
    fn ask_for_peek(&self) {
        let Some(peek) = &self.peek else { return };
        if peek.keys().any(|it| self.peeked(it).is_some()) {
            return;
        }
        if let (Some(key), Some(link)) = (peek.keys().next(), &self.link) {
            if key.issue {
                link.issue_detail(key.project, key.number);
            } else {
                link.pull_detail(key.project, key.number);
            }
        }
    }

    /// The server said that there is no such thing, so it may be the other one.
    pub fn is_no_such(&mut self, key: LinkKey) {
        let Some(peek) = &mut self.peek else { return };
        if (peek.project, peek.number) == (key.project, key.number) && peek.kinds.contains(&key.issue) {
            peek.kinds.retain(|it| *it != key.issue);
            self.ask_for_peek();
        }
    }

    fn peeked(&self, key: LinkKey) -> Option<LinkedItem> {
        // The pull request of a thread's branch is known without a link.
        let branch = || {
            let of = |id| self.state.threads.get(id).and_then(|it| it.project) == Some(key.project);
            let mut own = self.list.pulls.iter().filter(|it| !key.issue && of(it.0));
            own.find(|it| it.1.number == key.number).map(|it| LinkedItem::Pull(Box::new(it.1.clone())))
        };
        self.linked_item(key).or_else(|| self.ahead.item(key)).or_else(branch)
    }
}

/// Beside the number, as long as the pointer is on it.
pub fn card(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(peek) = app.peek.as_ref().filter(|it| it.rests && !it.kinds.is_empty()) else { return };
    if app.link_menu.is_some() {
        return;
    }
    let inside = match peek.keys().find_map(|it| app.peeked(it)) {
        Some(LinkedItem::Pull(it)) => of_pull(app, &it, look),
        Some(LinkedItem::Issue(it)) => of_issue(app, &it, look),
        // Without a server nothing comes.
        None if app.link.is_none() => return,
        None => {
            let quiet = look.theme.t.muted_foreground;
            let said =
                text(format!("#{} · {}", peek.number, look.texts.loading)).font(font::SMALL).color(quiet);
            row().key("waits").gap(8.0).center_y().child(crucible_kit::working(look, quiet)).child(said)
        }
    };
    HoverCard::new("number-card")
        .anchor_rect(peek.at)
        .placement(Placement::TopStart)
        .boundary(crate::view::BELOW_BAR)
        .gutter(6.0)
        .min_width(0.0)
        .max_width(WIDE)
        // Words shine through the glass of other cards, and this one lies in the middle of a text.
        .surface_fill(look.theme.t.popover.alpha(1.0))
        .open(true)
        .child(row().px(12.0).py(10.0).child(inside.min_w(0.0).shrink()))
        .build_overlay(&look.theme.kit, layer);
}

/// What it is called, with its state, and below that who began it and when something happened last.
fn about(
    app: &App,
    (glyph, ink, state): (&'static Icon, Color, &str),
    (title, number): (&str, String),
    (author, at): (&str, Option<Time>),
    look: &Look,
) -> El {
    let t = &look.theme.t;
    let small = |it: String| text(it).font(font::SMALL).color(t.muted_foreground);
    let sign = row().h(20.0).center_y().child(icon(glyph, 16.0).color(ink).a11y_hidden());
    // As a word on its own it begins with a capital.
    let mut letters = state.chars();
    let state: String = letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect();
    let title =
        text(title.to_owned()).key("title").font(font::UI_MEDIUM).color(t.foreground).wrap().max_lines(3);
    let head = row().key("head").gap(8.0).items_start().child(sign).child(title.min_w(0.0).shrink());
    let who = (!author.is_empty()).then(|| {
        let name = small(author.to_owned()).truncate().shrink();
        row()
            .key("author")
            .gap(4.0)
            .min_w(0.0)
            .shrink()
            .center_y()
            .child(face(look, author, 14.0))
            .child(name)
    });
    let line = row()
        .key("state")
        .pl(24.0)
        .gap(8.0)
        .center_y()
        .child(text(state).font(font::SMALL_MEDIUM).color(ink))
        .child(small(number))
        .children(who)
        .children(at.filter(|it| *it > 0).map(|it| small(overview::ago(it, app.now, look.texts))));
    col().key("about").min_w(0.0).gap(4.0).child(head).child(line)
}

fn of_pull(app: &App, pull: &Pull, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (glyph, ink, mark, _) = signs_of(pull.number, pull.state, pull.checks, look);
    let state = match pull.state {
        crucible_proto::PullState::Open => texts.pull_open,
        crucible_proto::PullState::Draft => texts.pull_draft,
        crucible_proto::PullState::Merged => texts.pull_merged,
        crucible_proto::PullState::Closed => texts.pull_closed,
    };
    let branch = (!pull.branch.is_empty()).then(|| {
        let name = text(pull.branch.clone()).font(font::SMALL).color(t.muted_foreground).truncate().shrink();
        let sign = icon(&icons::GIT_BRANCH, 12.0).color(t.muted_foreground).a11y_hidden();
        row().key("branch").gap(4.0).min_w(0.0).shrink().center_y().child(sign).child(name)
    });
    let count = |sign: &str, count: u64, ink| {
        (count > 0).then(|| text(format!("{sign}{count}")).font(font::even(font::SMALL)).color(ink))
    };
    let checks = mark.map(|it| row().key("checks").center_y().child(it));
    let counts = [count("+", pull.added, look.theme.added), count("−", pull.removed, look.theme.removed)];
    let parts: Vec<El> = branch.into_iter().chain(counts.into_iter().flatten()).chain(checks).collect();
    let last = (!parts.is_empty()).then(|| row().key("changes").pl(24.0).gap(8.0).center_y().children(parts));
    let at = Some(pull.updated.max(pull.created));
    let number = format!("#{}", pull.number);
    about(app, (glyph, ink, state), (&pull.title, number), (&pull.author, at), look).children(last)
}

fn of_issue(app: &App, issue: &Issue, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let small = |it: String| text(it).font(font::SMALL).color(t.muted_foreground);
    let comments = (issue.comments > 0).then(|| small((texts.comments)(issue.comments as usize)));
    let labels = tags(issue).into_iter().take(LABELS).map(|it| {
        row()
            .key(format!("label-{}", it.name))
            .h(18.0)
            .px(6.0)
            .min_w(0.0)
            .shrink()
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .fill(t.foreground.alpha(0.08))
            .child(small(it.name).truncate())
    });
    let labels: Vec<El> = labels.collect();
    let last = (!labels.is_empty() || comments.is_some())
        .then(|| row().key("labels").pl(24.0).gap(6.0).center_y().children(labels).children(comments));
    let said = (issue.title.as_str(), issue.called());
    about(app, sign(issue, look), said, (&issue.author, issue.updated), look).children(last)
}
