//! Which parts the row of a thread has and on which of its lines they stand, as the user arranged them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The names are written down in the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Title,
    ProjectIcon,
    ProjectName,
    Environment,
    Branch,
    /// What its agent did last.
    Step,
    Terminals,
    PullRequest,
    /// Those it is linked to.
    Issues,
    Agent,
    Subagents,
    /// When something happened last, or its state.
    Time,
    /// Takes the room that is left. There can be several.
    Spacer,
}

const NAMES: [(Part, &str); 13] = [
    (Part::Title, "title"),
    (Part::ProjectIcon, "projectIcon"),
    (Part::ProjectName, "projectName"),
    (Part::Environment, "environment"),
    (Part::Branch, "branch"),
    (Part::Step, "step"),
    (Part::Terminals, "terminals"),
    (Part::PullRequest, "pullRequest"),
    (Part::Issues, "issues"),
    (Part::Agent, "agents"),
    (Part::Subagents, "subagents"),
    (Part::Time, "time"),
    (Part::Spacer, "spacer"),
];

impl Part {
    fn name(self) -> &'static str {
        NAMES.iter().find(|it| it.0 == self).expect("every part has a name").1
    }

    /// The names of its two looks, the usual one first.
    fn forms(self) -> Option<[&'static str; 2]> {
        match self {
            Self::Title => Some(["truncate", "wrap"]),
            Self::Environment | Self::Branch => Some(["wide", "compact"]),
            _ => None,
        }
    }

    pub fn has_forms(self) -> bool {
        self.forms().is_some()
    }
}

/// What stood below the title in the settings of older windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Below {
    Nothing,
    Machine,
    Branch,
    Step,
}

/// A part in its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Piece {
    pub part: Part,
    /// It has its other look: a title takes two lines, a place shows only its sign.
    pub other: bool,
    /// Tells the spacers apart.
    nth: u16,
}

/// What names a piece while it is moved about.
pub type Key = (Part, u16);

impl Piece {
    pub fn key(&self) -> Key {
        (self.part, self.nth)
    }

    fn read(written: &str) -> Option<Self> {
        let (name, form) = written.split_once(':').unwrap_or((written, ""));
        let part = NAMES.iter().find(|it| it.1 == name)?.0;
        Some(Self { part, other: part.forms().is_some_and(|it| it[1] == form), nth: 0 })
    }

    fn written(self) -> String {
        match self.part.forms() {
            Some(forms) => format!("{}:{}", self.part.name(), forms[usize::from(self.other)]),
            None => self.part.name().to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Line {
    Top,
    Middle,
    Bottom,
    /// What is not shown.
    Hidden,
}

impl Line {
    pub const ALL: [Self; 4] = [Self::Top, Self::Middle, Self::Bottom, Self::Hidden];
    pub const SHOWN: [Self; 3] = [Self::Top, Self::Middle, Self::Bottom];

    fn name(self) -> &'static str {
        ["top", "middle", "bottom", "hidden"][self as usize]
    }
}

/// Says beside the lines which of them stay without anything on them. Either all do or none.
const KEEP: &str = "keep";
const KEPT: [Line; 2] = [Line::Middle, Line::Bottom];

type Written = BTreeMap<String, Vec<String>>;

/// Only what is not as usual is written down, so that another usual reaches everybody who never chose.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Written", into = "Written")]
pub struct Layout {
    lines: [Vec<Piece>; 4],
    /// All rows are as high as the highest, whatever there is to show in them.
    pub level: bool,
}

const USUAL: [&[&str]; 4] = [
    &["projectIcon", "projectName", "spacer", "time"],
    &["title"],
    &["environment", "branch", "spacer", "terminals", "subagents", "pullRequest", "issues", "agents"],
    &["step"],
];

impl Default for Layout {
    fn default() -> Self {
        let mut layout = Self::empty();
        layout.fill(true);
        layout
    }
}

impl Layout {
    fn empty() -> Self {
        Self { lines: Default::default(), level: false }
    }

    /// Puts what is nowhere yet where it usually is.
    fn fill(&mut self, spacers: bool) {
        for line in Line::ALL {
            for piece in USUAL[line as usize].iter().filter_map(|it| Piece::read(it)) {
                if spacers || piece.part != Part::Spacer {
                    self.place(line, piece);
                }
            }
        }
    }

    fn place(&mut self, line: Line, mut piece: Piece) {
        if piece.part == Part::Spacer {
            if line == Line::Hidden {
                return;
            }
            piece.nth = self.free();
        } else if self.find(piece.key()).is_some() {
            return;
        }
        // Every row needs its title.
        let nowhere = piece.part == Part::Title && line == Line::Hidden;
        let line = if nowhere { Line::Middle } else { line };
        self.lines[line as usize].push(piece);
    }

    /// A number that no spacer has.
    fn free(&self) -> u16 {
        (0..).find(|it| self.find((Part::Spacer, *it)).is_none()).expect("there are fewer spacers")
    }

    /// The layout that shows what an older window showed.
    pub fn after(below: Below) -> Self {
        let mut layout = Self::default();
        let part = match below {
            Below::Nothing | Below::Machine => return layout,
            Below::Branch => Part::Branch,
            Below::Step => Part::Step,
        };
        layout.put((part, 0), Line::Bottom, 0);
        layout.put((Part::Environment, 0), Line::Hidden, 0);
        layout
    }

    pub fn is_usual(&self) -> bool {
        self.written() == Self::default().written()
    }

    fn written(&self) -> Written {
        let line = |line: Line| {
            let pieces = self.on(line).iter().map(|it| it.written()).collect();
            (line.name().to_owned(), pieces)
        };
        let mut written: Written = Line::ALL.into_iter().map(line).collect();
        if self.level {
            written.insert(KEEP.to_owned(), KEPT.map(|it| it.name().to_owned()).into());
        }
        written
    }

    pub fn on(&self, line: Line) -> &[Piece] {
        &self.lines[line as usize]
    }

    /// Where a piece is.
    pub fn find(&self, key: Key) -> Option<(Line, usize)> {
        let at = |line: Line| Some((line, self.on(line).iter().position(|it| it.key() == key)?));
        Line::ALL.into_iter().find_map(at)
    }

    pub fn has(&self, part: Part) -> bool {
        !self.on(Line::Hidden).iter().any(|it| it.part == part)
    }

    pub fn piece(&self, key: Key) -> Option<Piece> {
        self.find(key).map(|(line, at)| self.on(line)[at])
    }

    /// The line of the title.
    pub fn titled(&self) -> Line {
        self.find((Part::Title, 0)).map_or(Line::Middle, |it| it.0)
    }

    /// Whether a long title takes a second line.
    pub fn wraps(&self) -> bool {
        self.piece((Part::Title, 0)).is_some_and(|it| it.other)
    }

    /// Whether a piece could go to that line.
    pub fn takes(line: Line, key: Key) -> bool {
        line != Line::Hidden || key.0 != Part::Title
    }

    /// Moves a piece to the place `at` among the others of a line. A spacer that is hidden is gone.
    pub fn put(&mut self, key: Key, line: Line, at: usize) {
        let Some((from, before)) = self.find(key).filter(|_| Self::takes(line, key)) else { return };
        let piece = self.lines[from as usize].remove(before);
        if piece.part == Part::Spacer && line == Line::Hidden {
            return;
        }
        let others = &mut self.lines[line as usize];
        others.insert(at.min(others.len()), piece);
    }

    pub fn show_as(&mut self, key: Key, other: bool) {
        if let Some((line, at)) = self.find(key).filter(|_| key.0.has_forms()) {
            self.lines[line as usize][at].other = other;
        }
    }

    /// A new spacer at the end of the last line.
    pub fn add_spacer(&mut self) {
        let nth = self.free();
        self.lines[Line::Bottom as usize].push(Piece { part: Part::Spacer, other: false, nth });
    }

    /// The pieces of each line, or nothing for a line that folds away because the thread has nothing for it. Its
    /// agent then stands on the line of the title. `has` says whether there is anything to show for a part.
    pub fn folded(&self, has: impl Fn(Part) -> bool) -> [Option<Vec<Piece>>; 3] {
        let lines = Line::SHOWN.map(|it| self.on(it).to_vec());
        fold(lines, self.titled(), self.level.then_some(&KEPT[..]), has)
    }

    /// The same below the project, where the title has the end of its line for itself: what stands beside it, and
    /// everything else on one line.
    pub fn nested(&self, has: impl Fn(Part) -> bool) -> [Option<Vec<Piece>>; 2] {
        let titled = self.titled();
        let own = |it: &&Piece| {
            !matches!(it.part, Part::ProjectIcon | Part::ProjectName | Part::Title | Part::Time)
        };
        let of = |line: Line| self.on(line).iter().filter(own).copied();
        let others = Line::SHOWN.into_iter().filter(|it| *it != titled).flat_map(of).collect();
        let lines = [Vec::new(), of(titled).collect(), only_between(others)];
        let [_, first, second] = fold(lines, Line::Middle, self.level.then_some(&[Line::Bottom][..]), has);
        [first, second]
    }
}

fn fold(
    mut lines: [Vec<Piece>; 3],
    titled: Line,
    kept: Option<&[Line]>,
    has: impl Fn(Part) -> bool,
) -> [Option<Vec<Piece>>; 3] {
    let mut gone = [false; 3];
    let mut agents = Vec::new();
    for line in KEPT.into_iter().filter(|it| *it != titled) {
        let pieces = &lines[line as usize];
        let stays = kept.is_some_and(|it| it.contains(&line)) && !pieces.is_empty();
        let said = |it: &Piece| !matches!(it.part, Part::Agent | Part::Spacer) && has(it.part);
        if !stays && !pieces.iter().any(said) {
            gone[line as usize] = true;
            agents.extend(pieces.iter().filter(|it| it.part == Part::Agent).copied());
        }
    }
    lines[titled as usize].extend(agents);
    let mut gone = gone.into_iter();
    lines.map(|it| (gone.next() == Some(false)).then_some(it))
}

/// Lines that became one keep a spacer only where it stands between two parts.
fn only_between(pieces: Vec<Piece>) -> Vec<Piece> {
    let spacer = |it: &Piece| it.part == Part::Spacer;
    let stays = |at: usize| {
        !spacer(&pieces[at])
            || (at > 0 && !spacer(&pieces[at - 1]) && pieces[at + 1..].iter().any(|it| !spacer(it)))
    };
    (0..pieces.len()).filter(|it| stays(*it)).map(|it| pieces[it]).collect()
}

impl From<Written> for Layout {
    fn from(written: Written) -> Self {
        let on = |line: Line| written.get(line.name()).into_iter().flatten();
        if Line::ALL.into_iter().all(|it| on(it).next().is_none()) {
            return Self::default();
        }
        let mut layout = Self::empty();
        layout.level =
            written.get(KEEP).is_some_and(|it| KEPT.iter().any(|line| it.iter().any(|it| it == line.name())));
        for line in Line::ALL {
            on(line).filter_map(|it| Piece::read(it)).for_each(|it| layout.place(line, it));
        }
        // What was added since then.
        layout.fill(false);
        layout
    }
}

impl From<Layout> for Written {
    fn from(layout: Layout) -> Self {
        if layout.is_usual() { Self::new() } else { layout.written() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(json: &str) -> Layout {
        serde_json::from_str(json).unwrap()
    }

    fn parts(pieces: &[Piece]) -> Vec<Part> {
        pieces.iter().map(|it| it.part).collect()
    }

    #[test]
    fn only_another_layout_is_written_down_and_unknown_parts_are_left_out() {
        assert_eq!(serde_json::to_string(&Layout::default()).unwrap(), "{}");
        assert_eq!(read("{}"), Layout::default());
        let layout =
            read(r#"{"top":["title:wrap","spacer","moon","time"],"hidden":["environment:compact"]}"#);
        assert_eq!(parts(layout.on(Line::Top))[..3], [Part::Title, Part::Spacer, Part::Time]);
        assert!(layout.wraps() && !layout.has(Part::Environment) && !layout.level);
        // What it does not name is where it usually is.
        assert!(parts(layout.on(Line::Top)).contains(&Part::ProjectIcon));
        assert!(parts(layout.on(Line::Bottom)).contains(&Part::Agent));
        assert_eq!(read(&serde_json::to_string(&layout).unwrap()), layout);
    }

    #[test]
    fn a_title_cannot_be_hidden_and_a_hidden_spacer_is_gone() {
        assert_eq!(read(r#"{"hidden":["title"]}"#).titled(), Line::Middle);
        let mut layout = Layout::default();
        layout.put((Part::Title, 0), Line::Hidden, 0);
        assert!(layout.is_usual());
        layout.add_spacer();
        let last = layout.on(Line::Bottom).last().unwrap().key();
        assert!(last.0 == Part::Spacer && !layout.is_usual());
        layout.put(last, Line::Top, 0);
        assert_eq!(layout.find(last), Some((Line::Top, 0)));
        layout.put(last, Line::Hidden, 0);
        assert!(layout.find(last).is_none() && layout.is_usual());
    }

    #[test]
    fn a_line_with_nothing_folds_and_leaves_its_agent_to_the_title() {
        let mut layout = Layout::default();
        let shown = layout.folded(|it| it != Part::Environment && it != Part::Terminals);
        assert!(shown[2].is_some(), "there is a pull request");
        let nothing = |it: Part| matches!(it, Part::Title | Part::Agent | Part::Time);
        let [_, title, last] = layout.folded(nothing);
        assert_eq!((parts(&title.unwrap()), last), (vec![Part::Title, Part::Agent], None));
        layout.level = true;
        assert!(layout.folded(nothing)[2].is_some());
    }

    #[test]
    fn below_its_project_everything_but_the_title_is_on_one_line() {
        let mut layout = Layout::default();
        layout.put((Part::PullRequest, 0), Line::Middle, 1);
        let [first, second] = layout.nested(|_| true);
        assert_eq!(parts(&first.unwrap()), [Part::PullRequest]);
        let second = parts(&second.unwrap());
        assert_eq!(second[..3], [Part::Environment, Part::Branch, Part::Spacer]);
        assert_eq!(second.last(), Some(&Part::Agent));
    }
}
