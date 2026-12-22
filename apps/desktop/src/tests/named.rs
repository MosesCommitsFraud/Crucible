//! Computers, models and projects behind an at sign.

use crucible_proto::{machines_in, models_in};
use rune::Key;

use super::{Window, scene};
use crate::app::App;
use crate::field::chips;

fn chosen(word: &str) -> String {
    chosen_after(word, |_| ())
}

/// What the first offer for a word writes, after a change to the app.
fn chosen_after(word: &str, change: fn(&mut App)) -> String {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-names"));
    window.settle();
    window.rt.update(|app, _| {
        change(app);
        *app.draft_mut() = rune::TextEdit::new("");
    });
    window.settle();
    window.click("/line/text/input");
    for letter in word.chars() {
        window.press(Key::Text(letter.to_string()));
    }
    window.settle();
    window.press(Key::Enter);
    window.settle();
    chips::source(window.rt.state.draft())
}

#[test]
fn a_computer_a_model_and_a_project_are_named_by_a_word_of_theirs() {
    let machine = chosen("@hetz");
    assert_eq!(machines_in(&machine)[0].1.id, "hetzner", "{machine}");
    let model = chosen("@opus");
    let named = &models_in(&model)[0].1;
    assert!(named.account == "claude" && named.model.contains("opus") && model.ends_with(") "), "{model}");
    let project = chosen("@harbor-api");
    assert!(project.starts_with('@') && project.ends_with("harbor-api/ "), "{project}");
}

#[test]
fn a_computer_that_agents_may_not_use_is_not_offered() {
    let written = chosen_after("@hetz", |app| {
        app.hosts.known.values_mut().flatten().for_each(|it| it.machine.agents = Default::default());
    });
    assert!(machines_in(&written).is_empty(), "{written}");
}
