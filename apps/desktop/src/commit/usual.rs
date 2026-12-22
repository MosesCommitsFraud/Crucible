//! The question before something goes to the branch that everyone works from: there after all, or to a new one.

use crucible_kit::{Button, Kind, Look, Size, Texts};
use crucible_theme::font;
use rune::{El, col, spacer, text};

use super::{Act, Leaving, Onward, notes};
use crate::app::App;
use crate::sheet::Sheet;

const WIDTH: f32 = 576.0;

impl App {
    fn forget_step(&mut self) {
        if let Some(leaving) = &mut self.leaving {
            leaving.asked = None;
        }
    }

    fn go_on_after(&mut self, apart: bool) {
        if let Some(act) = self.leaving.as_mut().and_then(|it| it.asked.take()) {
            self.go(act, apart);
        }
    }
}

/// What is asked, what that means, and what goes on with it.
fn words(act: Act, branch: &str, texts: &Texts) -> [String; 3] {
    let [title, why, act] = match act {
        Act::Commit(Onward::Open) => {
            [texts.commit_pull_usual, texts.commit_pull_usual_detail, texts.commit_push_create]
        }
        Act::Commit(_) => [texts.commit_push_usual, texts.commit_push_usual_detail, texts.commit_push_to],
        Act::Push(Onward::Open) | Act::Open => {
            [texts.push_pull_usual, texts.push_pull_usual_detail, texts.push_pull]
        }
        Act::Push(_) | Act::CatchUp | Act::Publish => {
            [texts.push_usual, texts.push_usual_detail, texts.push_to]
        }
    };
    [title, why, act].map(|it| it.replacen("{}", branch, 1))
}

pub fn dialog(leaving: &Leaving, act: Act, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    let found = &leaving.found;
    let branch = found.branch.as_deref().unwrap_or_default();
    let [title, why, there] = words(act, branch, texts);
    // The branch is named after the commit that is made for it.
    let why_not = match act {
        _ if !found.uncommitted => Some(texts.apart_without_changes),
        Act::Commit(_) => None,
        _ => Some(texts.apart_without_commit),
    };
    let muted = |key: &str, said: String| {
        text(said).key(key.to_owned()).font(font::SMALL).color(look.theme.t.muted_foreground).wrap().w_full()
    };
    let notes: Vec<El> = why_not
        .map(|it| muted("why-not", it.replacen("{}", branch, 1)))
        .into_iter()
        .chain(notes::guarded(found, look))
        .collect();
    let body = (!notes.is_empty()).then(|| col().gap(8.0).children(notes));
    let button = |words, kind| Button::new(words).kind(kind).size(Size::Sm);
    let buttons = vec![
        button(texts.abort, Kind::Outline).build(look, App::forget_step).key("cancel"),
        spacer(),
        button(&there, Kind::Outline).build(look, |app: &mut App| app.go_on_after(false)).key("there"),
        button(texts.go_on_apart, Kind::Main)
            .enabled(why_not.is_none())
            .build(look, |app: &mut App| app.go_on_after(true))
            .key("act"),
    ];
    let back = App::forget_step;
    Sheet { key: "usual-branch", title: &title, why: &why, width: WIDTH, body, buttons, back }
        .bare(look, layer);
}
