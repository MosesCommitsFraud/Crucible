//! Which pull requests the list shows, in which groups and in what order.

use std::cmp::Reverse;
use std::collections::HashSet;

use crucible_proto::{
    CheckState, Checks, ProjectId, Pull, PullRole, PullState, PullTraits, PullWhich, ReviewWanted, Reviewed,
    is_me,
};
use serde::{Deserialize, Serialize};

use super::need::Need;
use super::query;
use crate::checkout::reference::BETWEEN;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    All,
    #[default]
    Open,
    Closed,
    Merged,
}

impl State {
    pub const ALL: [Self; 4] = [Self::All, Self::Open, Self::Closed, Self::Merged];

    pub fn which(self) -> Option<PullWhich> {
        match self {
            Self::All => None,
            Self::Open => Some(PullWhich::Open),
            Self::Closed => Some(PullWhich::Closed),
            Self::Merged => Some(PullWhich::Merged),
        }
    }

    pub fn has(self, state: PullState) -> bool {
        match self {
            Self::All => true,
            Self::Open => matches!(state, PullState::Open | PullState::Draft),
            Self::Closed => state == PullState::Closed,
            Self::Merged => state == PullState::Merged,
        }
    }
}

/// What the user has to do with them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    #[default]
    All,
    Reviewing,
    Authored,
}

impl Part {
    pub const ALL: [Self; 3] = [Self::All, Self::Reviewing, Self::Authored];

    pub fn role(self) -> Option<PullRole> {
        match self {
            Self::All => None,
            Self::Reviewing => Some(PullRole::Reviewer),
            Self::Authored => Some(PullRole::Author),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    /// What could be merged next comes first.
    #[default]
    Ready,
    /// What waits for the user comes first.
    Blocked,
    Updated,
    Newest,
    Oldest,
    Largest,
    Smallest,
}

impl Sort {
    pub const ALL: [Self; 7] = [
        Self::Ready,
        Self::Blocked,
        Self::Updated,
        Self::Newest,
        Self::Oldest,
        Self::Largest,
        Self::Smallest,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry<'a> {
    pub project: ProjectId,
    pub pull: &'a Pull,
    /// It is merged by itself, once those before it are.
    pub queued: bool,
}

impl Entry<'_> {
    pub fn need(&self) -> Option<Need> {
        Need::of(self.pull).filter(|_| !self.queued)
    }
}

/// Why the entries of a group are in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// The user has to do something about them.
    Needs,
    Authored,
    Asked,
    Others,
    /// All that the user limited the list to.
    Only,
}

#[derive(Debug, PartialEq)]
pub struct Group<'a> {
    pub kind: Kind,
    pub entries: Vec<Entry<'a>>,
}

/// The host and the repository, such as `github.com` and `owner/name`.
pub fn place(url: &str) -> (&str, &str) {
    let rest = url.split_once("://").map_or(url, |it| it.1);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let ends = BETWEEN.into_iter().find_map(|it| path.split_once(it));
    (host, ends.map_or(path, |it| it.0))
}

/// The number in the address of a pull request.
pub fn number(url: &str) -> Option<u64> {
    let ends = BETWEEN.into_iter().find_map(|it| url.split_once(it));
    ends?.1.split(['/', '?', '#']).next()?.parse().ok()
}

/// The kinds of change that a title may begin with.
const KINDS: [&str; 11] =
    ["feat", "fix", "chore", "docs", "refactor", "test", "ci", "perf", "build", "style", "revert"];
/// How long the words in brackets at the beginning of a title get.
const BRACKETS: usize = 24;

/// How many bytes of a title only say what kind of change it is, such as `feat(checkout):` or `[ui]`.
pub fn prefix(title: &str) -> usize {
    let rest = if let Some(within) = title.strip_prefix('[') {
        let Some((words, rest)) = within.split_once(']') else { return 0 };
        if words.is_empty() || words.contains('[') || words.chars().count() > BRACKETS {
            return 0;
        }
        rest.strip_prefix(':').unwrap_or(rest)
    } else {
        let end = title.find(|it: char| !it.is_ascii_alphabetic()).unwrap_or(title.len());
        let (kind, rest) = title.split_at(end);
        if !KINDS.iter().any(|it| it.eq_ignore_ascii_case(kind)) {
            return 0;
        }
        let rest = match rest.strip_prefix('(').map(|it| it.split_once(')')) {
            Some(Some((scope, rest))) if !scope.is_empty() && !scope.contains('(') => rest,
            Some(_) => return 0,
            None => rest,
        };
        let Some(rest) = rest.strip_prefix('!').unwrap_or(rest).strip_prefix(':') else { return 0 };
        rest
    };
    // Something has to come after it.
    let names = rest.starts_with(char::is_whitespace) && !rest.trim().is_empty();
    if names { title.len() - rest.len() } else { 0 }
}

/// How the checks went as one word, or `None` without any.
pub fn outcome(checks: Checks) -> Option<CheckState> {
    if checks.failed > 0 {
        Some(CheckState::Failed)
    } else if checks.pending > 0 {
        Some(CheckState::Pending)
    } else {
        (checks.passed > 0).then_some(CheckState::Passed)
    }
}

/// Whether every word is somewhere in it.
pub fn has_words(pull: &Pull, words: &str) -> bool {
    let (_, repository) = place(&pull.url);
    let said = format!("#{} {} {repository} {} {}", pull.number, pull.title, pull.branch, pull.author);
    let said = said.to_lowercase();
    query::terms(&words.to_lowercase()).iter().all(|it| said.contains(it))
}

/// What the words find in what the list shows is worth more than this. Otherwise they are in the description.
pub const ELSEWHERE: u8 = 10;

/// How well the words fit.
pub fn score(pull: &Pull, words: &str) -> u8 {
    let terms = query::terms(&words.to_lowercase());
    let words = terms.join(" ");
    if words.is_empty() {
        return 0;
    }
    if pull.number.to_string() == words.trim_start_matches('#') {
        return 100;
    }
    let title = pull.title.to_lowercase();
    let mut single = terms.iter();
    if title == words {
        90
    } else if title.contains(&words) {
        80
    } else if single.clone().count() > 1 && single.clone().all(|it| title.contains(it.as_str())) {
        70
    } else if pull.branch.to_lowercase().contains(&words) {
        60
    } else if pull.author.to_lowercase().contains(&words) {
        50
    } else if place(&pull.url).1.to_lowercase().contains(&words) {
        40
    } else if single.any(|it| title.contains(it.as_str())) {
        30
    } else {
        ELSEWHERE
    }
}

/// What the forge was asked for, checked here once more: the answer may be older than the question.
pub fn fits(pull: &Pull, state: State, part: Part, traits: &PullTraits) -> bool {
    let part = match part {
        Part::All => true,
        Part::Reviewing => pull.asked,
        Part::Authored => pull.mine,
    };
    let draft = traits.draft.is_none_or(|it| it == (pull.state == PullState::Draft));
    let review = traits.review.is_none_or(|it| {
        pull.review
            == match it {
                ReviewWanted::Approved => Some(Reviewed::Approved),
                ReviewWanted::Refused => Some(Reviewed::Refused),
                ReviewWanted::Needed => Some(Reviewed::Needed),
                ReviewWanted::None => None,
            }
    });
    let checks = traits.passing.is_none_or(|it| {
        let wanted = if it { CheckState::Passed } else { CheckState::Failed };
        outcome(pull.checks).is_none_or(|it| it == wanted)
    });
    let has = |name: &String| pull.labels.iter().any(|it| it.name.eq_ignore_ascii_case(name.trim()));
    let labels = traits.labels.iter().all(|it| it.iter().any(has)) && !traits.without.iter().any(has);
    let author = traits.author.as_deref().is_none_or(|it| {
        if is_me(it) { pull.mine } else { pull.author.eq_ignore_ascii_case(it.trim_start_matches('@')) }
    });
    state.has(pull.state) && part && draft && review && checks && labels && author
}

fn size(pull: &Pull) -> u64 {
    pull.added + pull.removed
}

/// What changed last comes first.
fn by_update(entries: &mut [Entry]) {
    entries.sort_by_key(|it| Reverse(it.pull.updated));
}

fn waits(pull: &Pull) -> bool {
    matches!(pull.state, PullState::Open | PullState::Draft)
}

fn readiness(pull: &Pull) -> u8 {
    let passing = outcome(pull.checks) == Some(CheckState::Passed);
    if pull.conflicts {
        4
    } else if !waits(pull) {
        3
    } else if pull.state == PullState::Draft {
        2
    } else if passing && pull.review == Some(Reviewed::Approved) {
        0
    } else if passing {
        1
    } else {
        2
    }
}

/// How urgently it waits for whoever wrote it.
fn blocked(pull: &Pull) -> u8 {
    let checks = outcome(pull.checks);
    if !waits(pull) {
        6
    } else if pull.conflicts {
        0
    } else if pull.review == Some(Reviewed::Refused) {
        1
    } else if checks == Some(CheckState::Failed) {
        2
    } else if pull.state == PullState::Draft {
        3
    } else if checks == Some(CheckState::Passed) && pull.review == Some(Reviewed::Approved) {
        5
    } else {
        4
    }
}

fn sorted(entries: &mut [Entry], sort: Sort, role: Part) {
    by_update(entries);
    // One without a known size comes last.
    let measured = |it: &Pull| size(it) == 0;
    match sort {
        Sort::Updated => {}
        Sort::Ready => entries.sort_by_key(|it| (readiness(it.pull), measured(it.pull), size(it.pull))),
        Sort::Blocked => match role {
            Part::All => entries.sort_by_key(|it| match (it.pull.mine, it.pull.asked && waits(it.pull)) {
                (true, _) => (0, blocked(it.pull)),
                (_, true) => (1, 0),
                _ => (2, 0),
            }),
            Part::Authored => entries.sort_by_key(|it| blocked(it.pull)),
            Part::Reviewing => entries.sort_by_key(|it| !waits(it.pull)),
        },
        Sort::Newest => entries.sort_by_key(|it| Reverse(it.pull.created)),
        Sort::Oldest => entries.sort_by_key(|it| (it.pull.created == 0, it.pull.created)),
        Sort::Largest => entries.sort_by_key(|it| (measured(it.pull), Reverse(size(it.pull)))),
        Sort::Smallest => entries.sort_by_key(|it| (measured(it.pull), size(it.pull))),
    }
}

/// The entries in their groups. Several projects may share a repository, so each is taken once. With `words` what
/// fits them best comes first, unless another order than the usual one was chosen. Any other order is one of all
/// of them, which only reads as a single list.
pub fn grouped<'a>(entries: Vec<Entry<'a>>, part: Part, sort: Sort, words: &str) -> Vec<Group<'a>> {
    let mut seen = HashSet::new();
    let mut entries: Vec<_> = entries.into_iter().filter(|it| seen.insert(it.pull.url.as_str())).collect();
    by_update(&mut entries);
    let found = !words.trim().is_empty();
    if found {
        entries.sort_by_key(|it| Reverse(score(it.pull, words)));
    }
    let order = |entries: &mut Vec<Entry>, role| {
        if !found || !matches!(sort, Sort::Ready | Sort::Blocked | Sort::Updated) {
            sorted(entries, sort, role);
        }
    };
    let some = |groups: Vec<Group<'a>>| groups.into_iter().filter(|it| !it.entries.is_empty()).collect();
    if sort != Sort::default() {
        order(&mut entries, part);
        return some(vec![Group { kind: Kind::Only, entries }]);
    }
    let (mut needs, mut entries): (Vec<_>, Vec<_>) =
        entries.into_iter().partition(|it| !found && it.need().is_some());
    needs.sort_by_key(Entry::need);
    let alone = needs.is_empty();
    let needs = Group { kind: Kind::Needs, entries: needs };
    if part != Part::All {
        order(&mut entries, part);
        // Below another group it needs a name.
        let kind = match part {
            _ if alone => Kind::Only,
            Part::Authored => Kind::Authored,
            _ => Kind::Asked,
        };
        return some(vec![needs, Group { kind, entries }]);
    }
    let of = |it: &Entry| match (it.pull.mine, it.pull.asked) {
        (true, _) => Kind::Authored,
        (_, true) => Kind::Asked,
        _ => Kind::Others,
    };
    let roles = [(Kind::Authored, Part::Authored), (Kind::Asked, Part::Reviewing), (Kind::Others, Part::All)];
    let groups = roles.into_iter().map(|(kind, role)| {
        let mut entries: Vec<_> = entries.iter().filter(|it| of(it) == kind).copied().collect();
        order(&mut entries, role);
        Group { kind, entries }
    });
    some(std::iter::once(needs).chain(groups).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pull(number: u64) -> Pull {
        let url = format!("https://github.com/o/r/pull/{number}");
        Pull { number, url, updated: number, created: number, added: 1, ..Pull::default() }
    }

    fn numbers(pulls: &[Pull], part: Part, sort: Sort, words: &str) -> Vec<(Kind, Vec<u64>)> {
        let project = ProjectId::new();
        let entries = pulls.iter().map(|pull| Entry { project, pull, queued: false }).collect();
        let groups = grouped(entries, part, sort, words);
        groups.into_iter().map(|it| (it.kind, it.entries.iter().map(|it| it.pull.number).collect())).collect()
    }

    #[test]
    fn words_in_quotes_are_looked_for_together() {
        let pull = Pull { title: "Dark mode".into(), ..pull(1) };
        assert!(has_words(&pull, "\"dark mode\"") && score(&pull, "\"dark mode\"") > ELSEWHERE);
        assert!(!has_words(&pull, "\"mode dark\"") && has_words(&pull, "mode dark"));
    }

    #[test]
    fn the_address_says_where_it_is() {
        assert_eq!(place("https://github.com/o/r/pull/7"), ("github.com", "o/r"));
        assert_eq!(place("https://git.example.org"), ("git.example.org", ""));
        let theirs = "https://gitlab.example.org/a/b/c/-/merge_requests/12#note_3";
        assert_eq!((place(theirs), number(theirs)), (("gitlab.example.org", "a/b/c"), Some(12)));
        assert_eq!(number("https://github.com/o/r/pull/7/files"), Some(7));
        let azure = "https://dev.azure.com/o/p/_git/r/pullrequest/7?_a=files";
        assert_eq!((place(azure), number(azure)), (("dev.azure.com", "o/p/_git/r"), Some(7)));
        assert_eq!(number("https://github.com/o/r/issues/7"), None);
    }

    #[test]
    fn a_title_begins_with_the_kind_of_change() {
        let split = |title: &'static str| title.split_at(prefix(title));
        assert_eq!(split("feat(checkout): retry cards"), ("feat(checkout):", " retry cards"));
        assert_eq!(split("Fix!: say why"), ("Fix!:", " say why"));
        assert_eq!(split("[ui] a title"), ("[ui]", " a title"));
        assert_eq!(split("[ui]: a title"), ("[ui]:", " a title"));
        for whole in ["fixed: it", "feat it", "fix:it", "docs: ", "feat(): it", "feat(a: it", "[] it", "[ui"]
        {
            assert_eq!(prefix(whole), 0, "{whole}");
        }
        assert_eq!(prefix("[a name that is much too long for this] it"), 0);
    }

    #[test]
    fn the_users_own_come_before_what_they_should_review() {
        let pulls = [
            Pull { asked: true, ..pull(1) },
            pull(2),
            Pull { mine: true, asked: true, ..pull(3) },
            pull(2),
            pull(4),
        ];
        let expected = [(Kind::Needs, vec![1]), (Kind::Authored, vec![3]), (Kind::Others, vec![4, 2])];
        assert_eq!(numbers(&pulls, Part::All, Sort::Ready, ""), expected);
        // Any other order is one of all of them.
        assert_eq!(numbers(&pulls, Part::All, Sort::Updated, ""), [(Kind::Only, vec![4, 3, 2, 1])]);
        assert_eq!(numbers(&pulls[..1], Part::Reviewing, Sort::Updated, ""), [(Kind::Only, vec![1])]);
        assert_eq!(numbers(&[], Part::Reviewing, Sort::Updated, ""), []);
    }

    #[test]
    fn what_needs_the_user_comes_first_and_only_once() {
        let passed = Checks { passed: 1, ..Checks::default() };
        let mine = |number| Pull { mine: true, checks: passed, ..pull(number) };
        let pulls = [
            Pull { asked: true, ..pull(1) },
            Pull { review: Some(Reviewed::Approved), ..mine(2) },
            Pull { conflicts: true, ..mine(3) },
            Pull { review: Some(Reviewed::Needed), ..mine(4) },
            pull(5),
        ];
        let rest = [(Kind::Authored, vec![4]), (Kind::Others, vec![5])];
        let expected: Vec<_> = [(Kind::Needs, vec![3, 2, 1])].into_iter().chain(rest).collect();
        assert_eq!(numbers(&pulls, Part::All, Sort::Ready, ""), expected);
        // One part alone keeps its name below them.
        let own = [(Kind::Needs, vec![3, 2]), (Kind::Authored, vec![4])];
        assert_eq!(numbers(&pulls[1..4], Part::Authored, Sort::Ready, ""), own);
    }

    #[test]
    fn what_can_be_merged_next_comes_first() {
        let passed = Checks { passed: 1, ..Checks::default() };
        let failed = Checks { failed: 1, ..passed };
        let pulls = [
            Pull { conflicts: true, checks: passed, ..pull(1) },
            Pull { state: PullState::Merged, ..pull(2) },
            Pull { checks: failed, added: 9, ..pull(3) },
            Pull { state: PullState::Draft, checks: passed, ..pull(4) },
            Pull { checks: passed, ..pull(5) },
            Pull { checks: passed, review: Some(Reviewed::Approved), added: 50, ..pull(6) },
            Pull { added: 0, ..pull(7) },
        ];
        assert_eq!(numbers(&pulls, Part::All, Sort::Ready, ""), [(Kind::Others, vec![6, 5, 4, 3, 7, 2, 1])]);
        let mine = pulls.map(|it| Pull { mine: true, ..it });
        let blocked = [(Kind::Only, vec![1, 3, 4, 7, 5, 6, 2])];
        assert_eq!(numbers(&mine, Part::All, Sort::Blocked, ""), blocked);
        assert_eq!(numbers(&mine[2..6], Part::Authored, Sort::Largest, ""), [(Kind::Only, vec![6, 3, 5, 4])]);
        assert_eq!(numbers(&mine[..3], Part::Authored, Sort::Oldest, ""), [(Kind::Only, vec![1, 2, 3])]);
    }

    #[test]
    fn words_are_looked_for_in_what_a_line_shows() {
        let one =
            Pull { title: "Dark mode".into(), branch: "feat/dark".into(), author: "ana".into(), ..pull(1) };
        let two = Pull { title: "Say why".into(), author: "bob".into(), ..pull(2) };
        assert!(has_words(&one, "mode ANA") && has_words(&one, "#1 o/r") && !has_words(&one, "light"));
        assert_eq!([score(&one, "#1"), score(&one, "dark"), score(&one, "ana")], [100, 80, 50]);
        assert_eq!((score(&two, "dark"), score(&one, "")), (ELSEWHERE, 0));
        let both = [two, one];
        assert_eq!(numbers(&both, Part::All, Sort::Ready, "dark"), [(Kind::Others, vec![1, 2])]);
        assert_eq!(numbers(&both, Part::All, Sort::Newest, "dark"), [(Kind::Only, vec![2, 1])]);
    }

    #[test]
    fn an_answer_older_than_the_question_is_narrowed_here() {
        let label = |name: &str| crucible_proto::Label { name: name.into(), ..Default::default() };
        let one = Pull { author: "ana".into(), mine: true, labels: vec![label("Bug")], ..pull(1) };
        let has = |state, part, text: &str| fits(&one, state, part, &super::super::query::read(text).traits);
        assert!(has(
            State::Open,
            Part::Authored,
            "label:bug,ui -label:old author:@me draft:false review:none"
        ));
        assert!(has(State::All, Part::All, "checks:failing"), "nothing is known about its checks");
        for text in ["label:bug label:ui", "-label:bug", "author:bob", "is:draft", "review:approved"] {
            assert!(!has(State::Open, Part::All, text), "{text}");
        }
        assert!(!has(State::Merged, Part::All, "") && !has(State::Open, Part::Reviewing, ""));
    }
}
