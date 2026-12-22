//! Puts a guide right that a model wrote: it only shows what changed, and leaves no file out.

use std::collections::HashSet;

use crucible_git::Differing;
use crucible_proto::{Attention, Covered, Excerpt, Note, Stop};
use serde::Deserialize;

/// The most lines of an excerpt.
const LONGEST: u32 = 25;

/// As the model answers.
#[derive(Deserialize)]
pub struct Told {
    stops: Vec<Telling>,
}

#[derive(Deserialize)]
struct Telling {
    title: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    attention: Option<Attention>,
    #[serde(default)]
    excerpts: Vec<Shown>,
    #[serde(default)]
    files: Vec<Covered>,
    #[serde(default)]
    notes: Vec<Note>,
    #[serde(default)]
    questions: Vec<String>,
}

#[derive(Deserialize)]
struct Shown {
    path: String,
    side: String,
    start: u32,
    end: u32,
    #[serde(default)]
    caption: String,
}

fn says(it: &str) -> bool {
    !it.trim().is_empty()
}

pub fn settle(told: Told, differing: &Differing) -> Vec<Stop> {
    let changed: HashSet<&str> = differing.files.iter().map(String::as_str).collect();
    let stop = |it: Telling| {
        let excerpts = joined(it.excerpts.into_iter().filter_map(|it| within(it, differing)));
        let explains = |note: &Note| {
            let on = |it: &Excerpt| it.path == note.path && (it.from..=it.to).contains(&note.line);
            says(&note.title) && excerpts.iter().any(on)
        };
        Stop {
            notes: it.notes.into_iter().filter(explains).collect(),
            title: it.title,
            summary: it.summary,
            attention: it.attention.filter(|it| says(&it.note)),
            files: it.files.into_iter().filter(|it| changed.contains(it.path.as_str())).collect(),
            questions: it.questions.into_iter().filter(|it| says(it)).collect(),
            excerpts,
        }
    };
    let mut stops: Vec<Stop> = told.stops.into_iter().filter(|it| says(&it.title)).map(stop).collect();
    // Each file stands in one place, and rather where something of it is shown.
    let mut placed: HashSet<String> =
        stops.iter().flat_map(|it| &it.excerpts).map(|it| it.path.clone()).collect();
    for stop in &mut stops {
        stop.files.retain(|it| placed.insert(it.path.clone()));
    }
    let left: Vec<_> = differing.files.iter().filter(|it| !placed.contains(*it)).collect();
    if !left.is_empty() {
        stops.push(Stop {
            title: "Other files".into(),
            summary: "Changed files the tour does not otherwise cover.".into(),
            files: left.into_iter().map(|it| Covered { path: it.clone(), note: String::new() }).collect(),
            ..Stop::default()
        });
    }
    stops
}

/// As much of it as differs, or `None` if nothing does.
fn within(it: Shown, differing: &Differing) -> Option<Excerpt> {
    let (from, to) = (it.start.min(it.end), it.start.max(it.end));
    let removed = it.side == "old";
    let parts = differing.parts.iter().filter(|part| part.path == it.path);
    let parts = parts.map(|part| if removed { &part.old } else { &part.new });
    let mut parts = parts.filter(|part| !part.is_empty() && part.start <= to && from < part.end);
    let first = parts.next()?;
    let last = parts.next_back().unwrap_or(first);
    let (from, to) = (from.max(first.start), to.min(last.end - 1));
    Some(Excerpt { path: it.path, removed, from, to, caption: it.caption })
}

/// Those that touch become one, in the place of the first of them.
fn joined(excerpts: impl Iterator<Item = Excerpt>) -> Vec<Excerpt> {
    let mut all: Vec<Excerpt> = Vec::new();
    for mut it in excerpts {
        let touches = |other: &Excerpt| {
            other.path == it.path
                && other.removed == it.removed
                && other.from <= it.to.saturating_add(1)
                && it.from <= other.to.saturating_add(1)
        };
        let Some(place) = all.iter().position(touches) else {
            all.push(it);
            continue;
        };
        let (group, others): (Vec<_>, Vec<_>) = all.into_iter().partition(touches);
        for other in group.into_iter().rev() {
            (it.from, it.to) = (it.from.min(other.from), it.to.max(other.to));
            if !other.caption.is_empty() {
                it.caption = other.caption;
            }
        }
        all = others;
        all.insert(place, it);
    }
    for it in &mut all {
        it.to = it.to.min(it.from + LONGEST - 1);
    }
    all
}

#[cfg(test)]
mod tests {
    use crucible_git::Part;
    use serde_json::{Value, json};

    use super::*;

    fn differing() -> Differing {
        let part = |path: &str, old, new| Part { path: path.into(), old, new };
        Differing {
            files: ["a.rs", "b.rs", "c.lock"].map(Into::into).to_vec(),
            parts: vec![part("a.rs", 0..0, 10..21), part("a.rs", 40..45, 50..100), part("b.rs", 1..9, 1..1)],
        }
    }

    fn settled(stops: Value) -> Vec<Stop> {
        settle(serde_json::from_value(json!({ "stops": stops })).unwrap(), &differing())
    }

    fn excerpt(path: &str, side: &str, start: u32, end: u32) -> Value {
        json!({ "path": path, "side": side, "start": start, "end": end, "caption": format!("{start}") })
    }

    fn shown(stop: &Stop) -> Vec<(&str, bool, u32, u32, &str)> {
        stop.excerpts
            .iter()
            .map(|it| (it.path.as_str(), it.removed, it.from, it.to, it.caption.as_str()))
            .collect()
    }

    #[test]
    fn excerpts_show_only_what_differs() {
        let excerpts = [
            excerpt("a.rs", "new", 30, 5),
            excerpt("a.rs", "new", 25, 30),
            excerpt("a.rs", "old", 42, 60),
            excerpt("b.rs", "new", 1, 3),
            excerpt("b.rs", "old", 2, 3),
            excerpt("gone.rs", "new", 1, 3),
        ];
        let stops = settled(json!([{ "title": "One", "excerpts": excerpts }, { "title": " " }]));
        let expected =
            [("a.rs", false, 10, 20, "30"), ("a.rs", true, 42, 44, "42"), ("b.rs", true, 2, 3, "2")];
        assert_eq!(shown(&stops[0]), expected);
        assert_eq!(stops.len(), 2, "the one without a name is gone, and one has the rest");
    }

    #[test]
    fn excerpts_that_touch_become_one_and_none_is_too_long() {
        let excerpts = [
            excerpt("a.rs", "new", 50, 52),
            excerpt("a.rs", "new", 60, 65),
            excerpt("a.rs", "old", 40, 41),
            excerpt("a.rs", "new", 53, 59),
            excerpt("a.rs", "new", 66, 99),
        ];
        let stops = settled(json!([{ "title": "One", "excerpts": excerpts }]));
        assert_eq!(shown(&stops[0]), [("a.rs", false, 50, 74, "50"), ("a.rs", true, 40, 41, "40")]);
    }

    #[test]
    fn every_file_has_one_place() {
        let note = |path: &str, line: u32, title: &str| json!({ "path": path, "line": line, "title": title, "body": "" });
        let stops = settled(json!([
            {
                "title": "One",
                "attention": { "kind": "risk", "note": " " },
                "files": [{ "path": "a.rs", "note": "" }, { "path": "b.rs", "note": "x" }, { "path": "no", "note": "" }],
                "questions": ["", "Why?"],
            },
            {
                "title": "Two",
                "excerpts": [excerpt("a.rs", "new", 10, 12)],
                "files": [{ "path": "b.rs", "note": "again" }],
                "notes": [note("a.rs", 11, "Here"), note("a.rs", 13, "Below"), note("a.rs", 10, "")],
            },
        ]));
        let files = |at: usize| stops[at].files.iter().map(|it| it.path.as_str()).collect::<Vec<_>>();
        assert_eq!((files(0), files(1), files(2)), (vec!["b.rs"], vec![], vec!["c.lock"]));
        assert_eq!((stops[0].attention.is_none(), stops[0].questions.len()), (true, 1));
        assert_eq!(stops[1].notes.iter().map(|it| it.title.as_str()).collect::<Vec<_>>(), ["Here"]);
        assert_eq!(stops[2].title, "Other files");
    }
}
