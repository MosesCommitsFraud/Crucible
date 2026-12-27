//! Which line everything on the map belongs to. Nothing here knows of points or colours.

use crucible_proto::{Logged, PullState};

use super::super::Standing;
use super::super::layout::{Gone, Layout, Stand};

/// A pull request above the line of now.
#[derive(Clone, Copy, Debug)]
pub struct Waits {
    pub number: u64,
}

/// A thread that works, and its branch if it has one of its own.
#[derive(Clone, Copy, Debug)]
pub struct Works<'a> {
    pub branch: Option<&'a str>,
}

/// What a commit means for the project, as far as Git and the forge say so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Commit,
    /// The first one of a branch.
    Began,
    /// The usual branch came into another one.
    CaughtUp,
    /// It brought something into a branch.
    Merged,
}

/// The branches with all that stands above their commits.
pub struct Map {
    pub layout: Layout,
    /// Which of the branches each line's number means.
    pub given: Vec<usize>,
    /// What each row of the layout is.
    pub kinds: Vec<Kind>,
    /// The line of each pull request, if its branch is seen.
    pub waiting: Vec<Option<usize>>,
    /// The same for each thread that works.
    pub working: Vec<Option<usize>>,
}

impl Map {
    /// `gone` are the branches that only the forge still knows.
    pub fn new(
        commits: &[Logged],
        all: &[Standing],
        gone: &[Gone],
        (waits, works): (&[Waits], &[Works]),
        lanes: usize,
    ) -> Self {
        // Which one of those that wait it is.
        let asks = |it: &Standing| {
            let number = it.pull.filter(|it| matches!(it.state, PullState::Open | PullState::Draft))?.number;
            waits.iter().position(|it| it.number == number)
        };
        // A thread without a branch of its own works on what is checked out.
        let is_of = |it: &Standing, works: &Works| match works.branch {
            Some(name) => super::own_name(it.branch) == name,
            None => it.branch.here,
        };
        let is_worked_on = |it: &Standing| works.iter().any(|works| is_of(it, works));
        // The oldest pull request is next to the usual branch, so that the dashed lines stay apart. The others go by
        // their names, or a new commit would make them change places.
        let mut given: Vec<usize> = (0..all.len()).collect();
        given.sort_by_key(|at| {
            let it = &all[*at];
            let place = asks(it).map_or(usize::MAX, |it| waits.len() - it);
            (!it.branch.usual, place, !is_worked_on(it), &it.branch.name)
        });
        let stands: Vec<Stand> = given
            .iter()
            .map(|at| {
                let it = &all[*at];
                let on = it.branch.usual || asks(it).is_some() || is_worked_on(it);
                Stand {
                    tip: &it.branch.tip,
                    usual: it.branch.usual,
                    hidden: !on && it.is_over() && it.squashed.is_none() && it.branch.ahead != Some(0),
                    squashed: it.squashed,
                    on,
                }
            })
            .collect();
        let layout = Layout::new(commits, &stands, gone, lanes);
        // The line that has the last commit of a branch, if it goes on up to now.
        let line = |it: &Standing| {
            let row = layout.rows.iter().position(|at| commits[*at].id == it.branch.tip)?;
            Some(layout.dots[row].line).filter(|it| layout.lines[*it].on)
        };
        let waiting = (0..waits.len()).map(|at| {
            let of = all.iter().find(|it| asks(it) == Some(at))?;
            line(of).filter(|it| layout.lines[*it].tone > 0)
        });
        let working = works.iter().map(|it| line(all.iter().find(|of| is_of(of, it))?));
        Self {
            waiting: waiting.collect(),
            working: working.collect(),
            kinds: kinds(commits, all, gone, &layout),
            layout,
            given,
        }
    }
}

fn kinds(commits: &[Logged], all: &[Standing], gone: &[Gone], layout: &Layout) -> Vec<Kind> {
    let is_squash = |id: &str| all.iter().any(|it| it.squashed == Some(id));
    let on_usual = |id: &str| {
        let row = layout.rows.iter().position(|at| commits[*at].id == id);
        row.is_some_and(|row| layout.lines[layout.dots[row].line].tone == 0)
    };
    let kind = |(row, at): (usize, &usize)| {
        let (commit, line) = (&commits[*at], &layout.lines[layout.dots[row].line]);
        match commit.parents.get(1) {
            Some(other) if line.tone > 0 && on_usual(other) => Kind::CaughtUp,
            Some(_) => Kind::Merged,
            None if is_squash(&commit.id) || gone.iter().any(|it| it.into == *at) => Kind::Merged,
            // Where it left is known, so this is really its first.
            None if line.tone > 0 && line.last == row && line.from.is_some() => Kind::Began,
            None => Kind::Commit,
        }
    };
    layout.rows.iter().enumerate().map(kind).collect()
}

#[cfg(test)]
mod tests {
    use crucible_proto::{Branched, Pull};

    use super::*;

    fn commit(id: &str, parents: &[&str]) -> Logged {
        Logged {
            id: id.into(),
            title: id.into(),
            author: String::new(),
            at: 0,
            refs: Vec::new(),
            tags: Vec::new(),
            parents: parents.iter().map(|it| (*it).into()).collect(),
        }
    }

    fn branch(name: &str, tip: &str) -> Branched {
        Branched { name: name.into(), tip: tip.into(), usual: name == "main", ..Branched::default() }
    }

    fn stands<'a>(branch: &'a Branched, pull: Option<&'a Pull>) -> Standing<'a> {
        Standing { branch, pull, threads: Vec::new(), squashed: None }
    }

    /// `a` caught up with main once, and `b` has one commit.
    fn commits() -> Vec<Logged> {
        vec![
            commit("a3", &["a2"]),
            commit("m3", &["m2"]),
            commit("b1", &["m2"]),
            commit("a2", &["a1", "m2"]),
            commit("m2", &["m1"]),
            commit("a1", &["m1"]),
            commit("m1", &[]),
        ]
    }

    #[test]
    fn everything_finds_its_line() {
        let (main, a, b) = (branch("main", "m3"), branch("a", "a3"), branch("b", "b1"));
        let pull = Pull { number: 7, branch: "a".into(), base: "main".into(), ..Pull::default() };
        let all = [stands(&main, None), stands(&a, Some(&pull)), stands(&b, None)];
        let waits = [Waits { number: 9 }, Waits { number: 7 }];
        let works = [Works { branch: Some("b") }, Works { branch: Some("gone") }, Works { branch: None }];
        let map = Map::new(&commits(), &all, &[Gone { into: 1, from: Some(4) }], (&waits, &works), 8);
        // Nobody knows the branch of 9 here.
        assert_eq!(map.waiting[0], None);
        let line = |at: usize| &map.layout.lines[at];
        let of = |it: Option<usize>| map.given[line(it.unwrap()).branch.unwrap()];
        assert_eq!((of(map.waiting[1]), of(map.working[0])), (1, 2));
        assert_eq!(map.working[1..], [None, None]);
        // What goes on up to now has its lane for itself.
        assert!(map.layout.lines.iter().all(|it| it.on));
        let kinds: Vec<(&str, Kind)> =
            map.layout.rows.iter().zip(&map.kinds).map(|(at, kind)| (ID[*at], *kind)).collect();
        assert_eq!(
            kinds,
            [
                ("a3", Kind::Commit),
                ("m3", Kind::Merged),
                ("b1", Kind::Began),
                ("a2", Kind::CaughtUp),
                ("m2", Kind::Commit),
                ("a1", Kind::Began),
                ("m1", Kind::Commit),
            ]
        );
    }

    const ID: [&str; 7] = ["a3", "m3", "b1", "a2", "m2", "a1", "m1"];

    #[test]
    fn an_empty_repository_has_no_lines() {
        let map = Map::new(&[], &[], &[], (&[Waits { number: 1 }], &[Works { branch: None }]), 8);
        assert!(map.layout.rows.is_empty() && map.waiting == [None] && map.working == [None]);
    }
}
