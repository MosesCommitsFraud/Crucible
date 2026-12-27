//! Where the commits of all branches stand to each other: which line each is on, and where a line leaves another and
//! joins it. Nothing here knows of points or colours.
//!
//! A row is a commit, the newest first. Whoever draws from left to right counts the rows from the last one, and
//! takes the lanes for rows.

use std::collections::HashMap;

use crucible_proto::Logged;

/// A branch as far as its place matters. The first ones get a lane first.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stand<'a> {
    pub tip: &'a str,
    /// It is the one that has the first lane.
    pub usual: bool,
    /// It is over, and what only it has is left out.
    pub hidden: bool,
    /// It goes on up to now, so its lane is its own above its last commit too.
    pub on: bool,
    /// The commit that brought in all of it as one. Git knows nothing of that.
    pub squashed: Option<&'a str>,
}

/// The place of a commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dot {
    pub row: usize,
    pub lane: usize,
    /// Which of the lines it is on.
    pub line: usize,
}

/// A branch that came in as one commit and is gone, so that Git knows nothing of it. The forge does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gone {
    /// The commit that brought it in.
    pub into: usize,
    /// The one it began at. `None` if that is older than all that is known.
    pub from: Option<usize>,
}

/// The way of such a branch beside the commits, which has none of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Side {
    pub lane: usize,
    pub tone: usize,
    pub into: Dot,
    pub from: Option<Dot>,
}

/// The commits that follow on each other without a turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// Which of the branches it is. `None` for one that was merged and is gone.
    pub branch: Option<usize>,
    pub lane: usize,
    /// Lines that are beside each other or touch have different ones. The usual branch has 0, and only it.
    pub tone: usize,
    /// The rows of its newest and its oldest commit.
    pub first: usize,
    pub last: usize,
    /// Where it left another line. `None` if it began here, or before all that is known.
    pub from: Option<Dot>,
    /// It goes on before what is known.
    pub open: bool,
    /// It goes on above its newest commit.
    pub on: bool,
}

/// Where the work of one line comes into another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Join {
    pub of: Dot,
    pub into: Dot,
    /// As one commit, so that Git sees no connection.
    pub squashed: bool,
}

/// What is seen of a line in one row. Lanes are from the left, and `line` says whose it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    /// Between the middle of the row and its upper edge.
    Up { lane: usize, line: usize },
    /// Between the middle of the row and its lower edge.
    Down { lane: usize, line: usize },
    /// From the commit in this row up into the lane of a line that left here.
    Leaves { from: usize, to: usize, line: usize },
    /// From below into the commit of this row.
    Joins { from: usize, to: usize, line: usize, squashed: bool },
    /// Like `Up` and `Down` of a join that Git does not know of.
    Faint { lane: usize, line: usize, up: bool },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    /// Which of the commits is in each row.
    pub rows: Vec<usize>,
    /// The place of the commit in each row.
    pub dots: Vec<Dot>,
    pub lines: Vec<Line>,
    pub joins: Vec<Join>,
    /// One for each branch that is gone, if there was a lane for it.
    pub sides: Vec<Option<Side>>,
    /// How many lanes there are.
    pub lanes: usize,
    /// The branches without a place, because too many go on at the same time or all of theirs is older.
    pub left_out: Vec<usize>,
}

/// Rows between the ends of a line and of all that belongs to it.
#[derive(Clone, Copy)]
struct Span {
    top: usize,
    end: usize,
}

struct Draft {
    branch: Option<usize>,
    commits: Vec<usize>,
}

impl Layout {
    /// At most `most` lanes. `commits` stand in the order of the rows, and none before those that follow on it.
    pub fn new(commits: &[Logged], branches: &[Stand], over: &[Gone], most: usize) -> Self {
        let at: HashMap<&str, usize> =
            commits.iter().enumerate().map(|(at, it)| (it.id.as_str(), at)).collect();
        let place = |id: &str| at.get(id).copied();
        let gone = gone(commits, branches, &at);

        // Each commit is on one line: the usual branch takes its own first, and then the ones that others began at.
        let mut owner: Vec<Option<usize>> = vec![None; commits.len()];
        let mut drafts: Vec<Draft> = Vec::new();
        let take =
            |branch: Option<usize>, tip: usize, owner: &mut Vec<Option<usize>>, drafts: &mut Vec<Draft>| {
                let mut own = Vec::new();
                let mut next = Some(tip);
                while let Some(it) = next.filter(|it| owner[*it].is_none() && !gone[*it]) {
                    owner[it] = Some(drafts.len());
                    own.push(it);
                    next = commits[it].parents.first().and_then(|it| place(it));
                }
                if !own.is_empty() {
                    drafts.push(Draft { branch, commits: own });
                }
            };
        let mut left_out = Vec::new();
        let mut order: Vec<usize> = Vec::new();
        for (at, it) in branches.iter().enumerate() {
            match place(it.tip) {
                Some(_) if !it.hidden || it.usual => order.push(at),
                _ if it.hidden => {}
                _ => left_out.push(at),
            }
        }
        // The one whose last commit is the oldest cannot have begun at another of them.
        order.sort_by_key(|it| (!branches[*it].usual, std::cmp::Reverse(place(branches[*it].tip))));
        for it in order {
            if let Some(tip) = place(branches[it].tip) {
                take(Some(it), tip, &mut owner, &mut drafts);
            }
        }
        for it in 0..commits.len() {
            take(None, it, &mut owner, &mut drafts);
        }

        let squashes = drafts.iter().filter_map(|it| {
            let into = place(branches[it.branch?].squashed?)?;
            let tip = it.commits[0];
            (into < tip && owner[into].is_some() && owner[into] != owner[tip]).then_some((tip, into, true))
        });
        let merges = commits.iter().enumerate().filter(|it| !gone[it.0]).flat_map(|(into, it)| {
            let others = it.parents.iter().skip(1).filter_map(|it| place(it));
            others.filter(|it| !gone[*it]).map(move |of| (of, into, false))
        });
        let mut edges: Vec<(usize, usize, bool)> = squashes.collect();
        edges.extend(merges);

        let on = |it: &Draft| it.branch.is_some_and(|it| branches[it].on);
        let mut spans: Vec<Span> = drafts
            .iter()
            .enumerate()
            .map(|(this, it)| {
                let last = it.commits[it.commits.len() - 1];
                let joins = edges.iter().filter(|edge| owner[edge.0] == Some(this)).map(|edge| edge.1);
                let end = match commits[last].parents.first() {
                    Some(parent) => place(parent).filter(|it| !gone[*it]).unwrap_or(commits.len()),
                    None => last + 1,
                };
                let top = joins.chain([it.commits[0]]).min().unwrap_or(last);
                Span { top: if on(it) { 0 } else { top }, end }
            })
            .collect();

        // The usual branch has the first lane for itself. Then the branches choose as they were given.
        let mut turns: Vec<usize> = (0..drafts.len()).collect();
        turns.sort_by_key(|it| {
            drafts[*it].branch.map_or((2, *it), |at| (usize::from(!branches[at].usual), at))
        });
        let has_usual = drafts.iter().any(|it| it.branch.is_some_and(|it| branches[it].usual));
        // One that began at the end of another does not go on in its lane, or the two would look like one.
        let left = |it: &Draft| owner[place(commits[*it.commits.last()?].parents.first()?)?];
        let left: Vec<Option<usize>> = drafts.iter().map(left).collect();
        let mut taken: Vec<Vec<usize>> = Vec::new();
        let mut lane_of: Vec<Option<usize>> = vec![None; drafts.len()];
        let mut tones = vec![0; drafts.len()];
        for it in turns {
            let span = spans[it];
            let usual = drafts[it].branch.is_some_and(|it| branches[it].usual);
            let beside = |other: usize| {
                let apart = span.end <= spans[other].top || spans[other].end <= span.top;
                apart && left[it] != Some(other) && left[other] != Some(it)
            };
            let free = |all: &Vec<usize>| all.iter().all(|other| beside(*other));
            let first = usize::from(has_usual && !usual);
            let lane = (first..taken.len()).find(|it| free(&taken[*it])).unwrap_or(taken.len().max(first));
            if lane >= most.max(1) {
                left_out.extend(drafts[it].branch);
                continue;
            }
            taken.resize_with(taken.len().max(lane + 1), Vec::new);
            if !usual {
                let touches = |other: &usize| span.top <= spans[*other].end && spans[*other].top <= span.end;
                let near: Vec<usize> =
                    taken.iter().flatten().filter(|it| touches(it)).map(|it| tones[*it]).collect();
                tones[it] = (1..).find(|it| !near.contains(it)).unwrap_or(1);
            }
            taken[lane].push(it);
            lane_of[it] = Some(lane);
        }

        // What is gone takes the room that is left, the newest first.
        let mut turns: Vec<usize> = (0..over.len()).collect();
        turns.sort_by_key(|it| (over[*it].into, over[*it].from));
        let mut beside: Vec<Option<(usize, usize)>> = vec![None; over.len()];
        for it in turns {
            let has_lane = |at: usize| owner[at].is_some_and(|it| lane_of[it].is_some());
            let (into, from) = (over[it].into, over[it].from);
            if !has_lane(into) || from.is_some_and(|from| from <= into || !has_lane(from)) {
                continue;
            }
            let span = Span { top: into, end: from.unwrap_or(commits.len()) };
            let free = |all: &Vec<usize>| {
                all.iter().all(|it| span.end <= spans[*it].top || spans[*it].end <= span.top)
            };
            let first = usize::from(has_usual);
            let lane = (first..taken.len()).find(|it| free(&taken[*it])).unwrap_or(taken.len().max(first));
            if lane >= most.max(1) {
                continue;
            }
            taken.resize_with(taken.len().max(lane + 1), Vec::new);
            let touches = |other: &&usize| span.top <= spans[**other].end && spans[**other].top <= span.end;
            let near: Vec<usize> = taken.iter().flatten().filter(touches).map(|it| tones[*it]).collect();
            let tone = (1..).find(|it| !near.contains(it)).unwrap_or(1);
            taken[lane].push(spans.len());
            spans.push(span);
            tones.push(tone);
            beside[it] = Some((lane, tone));
        }

        // Only now it is known which commits are seen, and so in which row each is.
        let mut rows = Vec::new();
        let mut dots: Vec<Dot> = Vec::new();
        let mut seen: Vec<Option<Dot>> = vec![None; commits.len()];
        let mut number: HashMap<usize, usize> = HashMap::new();
        for (it, owner) in owner.iter().enumerate() {
            let Some((draft, lane)) = owner.and_then(|it| Some((it, lane_of[it]?))) else { continue };
            let next = number.len();
            let line = *number.entry(draft).or_insert(next);
            let dot = Dot { row: rows.len(), lane, line };
            rows.push(it);
            dots.push(dot);
            seen[it] = Some(dot);
        }
        let mut lines: Vec<(usize, Line)> = number
            .into_iter()
            .filter_map(|(draft, line)| {
                let own = &drafts[draft].commits;
                let (first, last) = (seen[own[0]]?, seen[own[own.len() - 1]]?);
                let parent = commits[own[own.len() - 1]].parents.first();
                let from = parent.and_then(|it| seen[place(it)?]);
                let open = parent.is_some() && from.is_none();
                let branch = drafts[draft].branch;
                let (lane, tone) = (first.lane, tones[draft]);
                let on = on(&drafts[draft]);
                Some((line, Line { branch, lane, tone, first: first.row, last: last.row, from, open, on }))
            })
            .collect();
        lines.sort_by_key(|it| it.0);
        let joins = edges
            .into_iter()
            .filter_map(|(of, into, squashed)| Some(Join { of: seen[of]?, into: seen[into]?, squashed }));
        let sides = over.iter().zip(beside).map(|(it, place)| {
            let (lane, tone) = place?;
            Some(Side { lane, tone, into: seen[it.into]?, from: it.from.and_then(|it| seen[it]) })
        });
        left_out.sort_unstable();
        Self {
            sides: sides.collect(),
            joins: joins.collect(),
            rows,
            dots,
            lines: lines.into_iter().map(|it| it.1).collect(),
            lanes: taken.len(),
            left_out,
        }
    }

    /// The tone of what a piece belongs to: the lines come first, and then what is gone.
    pub fn tone(&self, line: usize) -> usize {
        match line.checked_sub(self.lines.len()) {
            Some(at) => self.sides.get(at).copied().flatten().map_or(0, |it| it.tone),
            None => self.lines[line].tone,
        }
    }

    /// What each row shows of the lines, so that it can be drawn by itself.
    pub fn pieces(&self) -> Vec<Vec<Piece>> {
        let mut all = vec![Vec::new(); self.rows.len()];
        for (line, it) in self.lines.iter().enumerate() {
            let lane = it.lane;
            if it.on {
                for row in &mut all[..it.first] {
                    row.extend([Piece::Up { lane, line }, Piece::Down { lane, line }]);
                }
                all[it.first].push(Piece::Up { lane, line });
            }
            for row in it.first..it.last {
                all[row].push(Piece::Down { lane, line });
                all[row + 1].push(Piece::Up { lane, line });
            }
            match it.from {
                Some(from) => {
                    all[it.last].push(Piece::Down { lane, line });
                    for row in &mut all[it.last + 1..from.row] {
                        row.extend([Piece::Up { lane, line }, Piece::Down { lane, line }]);
                    }
                    all[from.row].push(Piece::Leaves { from: from.lane, to: lane, line });
                }
                None if it.open => {
                    all[it.last].push(Piece::Down { lane, line });
                    for row in &mut all[it.last + 1..] {
                        row.extend([Piece::Up { lane, line }, Piece::Down { lane, line }]);
                    }
                }
                None => {}
            }
        }
        for it in &self.joins {
            let (lane, line, squashed) = (it.of.lane, it.of.line, it.squashed);
            all[it.into.row].push(Piece::Joins { from: lane, to: it.into.lane, line, squashed });
            // Below its own newest commit the line is there already.
            let to = it.of.row.min(self.lines[line].first);
            let mut up = |row: usize, up: bool| {
                all[row].push(match (squashed, up) {
                    (true, up) => Piece::Faint { lane, line, up },
                    (false, true) => Piece::Up { lane, line },
                    (false, false) => Piece::Down { lane, line },
                });
            };
            if to > it.into.row {
                (it.into.row + 1..to).for_each(|row| {
                    up(row, true);
                    up(row, false);
                });
                up(to, true);
            }
        }
        for (at, it) in self.sides.iter().enumerate() {
            let Some(it) = it else { continue };
            let (lane, line) = (it.lane, self.lines.len() + at);
            all[it.into.row].push(Piece::Joins { from: lane, to: it.into.lane, line, squashed: false });
            let end = it.from.map_or(self.rows.len(), |it| it.row);
            for row in &mut all[it.into.row + 1..end] {
                row.extend([Piece::Up { lane, line }, Piece::Down { lane, line }]);
            }
            if let Some(from) = it.from {
                all[from.row].push(Piece::Leaves { from: from.lane, to: lane, line });
            }
        }
        all
    }
}

/// The commits that only branches have that are over.
fn gone(commits: &[Logged], branches: &[Stand], at: &HashMap<&str, usize>) -> Vec<bool> {
    let reach = |hidden: bool| {
        let mut has = vec![false; commits.len()];
        let tips = branches.iter().filter(|it| (it.hidden && !it.usual) == hidden);
        tips.filter_map(|it| at.get(it.tip)).for_each(|it| has[*it] = true);
        for it in 0..commits.len() {
            if has[it] {
                commits[it]
                    .parents
                    .iter()
                    .filter_map(|it| at.get(it.as_str()))
                    .for_each(|it| has[*it] = true);
            }
        }
        has
    };
    reach(true).into_iter().zip(reach(false)).map(|(over, still)| over && !still).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each as its id and its parents.
    fn commits(all: &[&str]) -> Vec<Logged> {
        let one = |it: &&str| {
            let mut ids = it.split(' ').map(str::to_owned);
            let id = ids.next().unwrap_or_default();
            let (title, author) = (id.clone(), String::new());
            Logged { id, title, author, at: 0, refs: Vec::new(), tags: Vec::new(), parents: ids.collect() }
        };
        all.iter().map(one).collect()
    }

    fn main() -> Stand<'static> {
        Stand { tip: "m3", usual: true, ..Stand::default() }
    }

    fn branch(tip: &str) -> Stand<'_> {
        Stand { tip, ..Stand::default() }
    }

    fn lanes(it: &Layout) -> Vec<usize> {
        it.dots.iter().map(|it| it.lane).collect()
    }

    #[test]
    fn a_branch_leaves_the_usual_one_and_another_begins_at_it() {
        let all = commits(&["b1 a2", "m3 m2", "a2 a1", "a1 m1", "m2 m1", "m1"]);
        let it = Layout::new(&all, &[main(), branch("b1"), branch("a2")], &[], 8);
        assert_eq!((lanes(&it), it.lanes), (vec![1, 0, 2, 2, 0, 0], 3));
        let of = |branch: usize| it.lines.iter().find(|it| it.branch == Some(branch)).unwrap();
        assert_eq!((of(2).first, of(2).last, of(2).from), (2, 3, Some(it.dots[5])));
        assert_eq!((of(1).from, of(1).open), (Some(it.dots[2]), false));
        let pieces = it.pieces();
        let line = it.dots[2].line;
        assert!(pieces[5].contains(&Piece::Leaves { from: 0, to: 2, line }));
        assert!(
            pieces[4].contains(&Piece::Up { lane: 2, line })
                && pieces[4].contains(&Piece::Down { lane: 2, line })
        );
    }

    #[test]
    fn what_was_merged_joins_and_its_lane_is_free_again() {
        // `x` was merged and is gone, and `a1` begins only after that.
        let all = commits(&["a1 m3", "m3 m2 x2", "x2 x1", "x1 m1", "m2 m1", "m1"]);
        let it = Layout::new(&all, &[main(), branch("a1")], &[], 8);
        assert_eq!((lanes(&it), it.lanes), (vec![1, 0, 1, 1, 0, 0], 2));
        assert_eq!(it.joins, [Join { of: it.dots[2], into: it.dots[1], squashed: false }]);
        let line = it.dots[2].line;
        assert_eq!(it.lines[line].branch, None);
        // They follow on each other in one lane, and are still told apart.
        assert_eq!((it.lines[line].tone, it.lines[it.dots[0].line].tone), (2, 1));
        assert_eq!(it.lines[it.dots[1].line].tone, 0);
        let pieces = it.pieces();
        assert!(pieces[1].contains(&Piece::Joins { from: 1, to: 0, line, squashed: false }));
        assert!(pieces[2].contains(&Piece::Up { lane: 1, line }));
    }

    #[test]
    fn what_came_in_as_one_commit_joins_there() {
        let all = commits(&["m3 m2", "a2 a1", "a1 m1", "m2 m1", "m1"]);
        let squashed = Stand { squashed: Some("m3"), ..branch("a2") };
        let it = Layout::new(&all, &[main(), squashed], &[], 8);
        assert_eq!(it.joins, [Join { of: it.dots[1], into: it.dots[0], squashed: true }]);
        // Over without a trace of where it went, what it had is left out.
        let hidden = Stand { hidden: true, ..branch("a2") };
        let it = Layout::new(&all, &[main(), hidden], &[], 8);
        assert_eq!((it.rows, it.lanes, it.left_out), (vec![0, 3, 4], 1, Vec::new()));
    }

    #[test]
    fn what_is_gone_goes_beside_the_commits_it_went_past() {
        let all = commits(&["m4 m3", "m3 m2", "m2 m1", "m1 m0"]);
        let gone = |into, from| Gone { into, from };
        let main = Stand { tip: "m4", usual: true, ..Stand::default() };
        // The first two go on at the same time. The third begins where the second one ends, in the same lane.
        let over = [gone(0, Some(2)), gone(1, Some(2)), gone(2, Some(3)), gone(2, None)];
        let it = Layout::new(&all, &[main], &over, 8);
        assert_eq!((lanes(&it), it.lanes), (vec![0; 4], 3));
        let side = |at: usize| it.sides[at].unwrap();
        assert_eq!([0, 1, 2, 3].map(|at| side(at).lane), [1, 2, 2, 1]);
        assert!(side(0).tone != side(1).tone && side(1).tone != side(2).tone && side(2).tone != 0);
        let (pieces, line) = (it.pieces(), it.lines.len());
        assert!(pieces[0].contains(&Piece::Joins { from: 1, to: 0, line, squashed: false }));
        assert!(pieces[1].contains(&Piece::Up { lane: 1, line }));
        assert!(pieces[2].contains(&Piece::Leaves { from: 0, to: 1, line }));
        assert!(pieces[3].contains(&Piece::Down { lane: 1, line: line + 3 }));
        assert_eq!(it.tone(line), side(0).tone);
        // Nothing goes back in time, and what has no lane is not drawn.
        assert_eq!(Layout::new(&all, &[main], &[gone(2, Some(1))], 8).sides, [None]);
        assert_eq!(Layout::new(&all, &[main], &over, 2).sides.iter().flatten().count(), 2);
    }

    #[test]
    fn those_without_a_lane_are_named_and_what_is_older_goes_on() {
        let all = commits(&["a1 m1", "b1 m1", "m3 m2", "c1 old", "m2 m1", "m1 m0"]);
        let it =
            Layout::new(&all, &[main(), branch("a1"), branch("c1"), branch("b1"), branch("lost")], &[], 3);
        assert_eq!((it.left_out.as_slice(), it.lanes), ([3, 4].as_slice(), 3));
        assert_eq!(it.rows, [0, 2, 3, 4, 5]);
        let c1 = it.lines.iter().find(|it| it.branch == Some(2)).unwrap();
        assert!(c1.open && c1.from.is_none());
        let line = it.dots[2].line;
        assert!(it.pieces()[4].contains(&Piece::Down { lane: c1.lane, line }));
        assert_eq!(Layout::new(&[], &[], &[], 3), Layout::default());
    }
}
