//! What the file of a project wants to run for its worktrees, and whether the user agreed to it. The looks are those of
//! T3 Code, see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, Kind, Look, Size, Tone, badge};
use crucible_proto::{Command, Project, WorktreeSetup};
use crucible_theme::{font, size};
use rune::{El, ScrollSpec, TextStyle, col, row, text};

use crate::app::App;

const COMMAND: TextStyle = TextStyle { size: 12.0, line_height: 18.0, ..font::CODE };
/// Longer commands scroll.
const MOST: f32 = 192.0;

/// `None` as long as the file wants nothing.
pub fn commands(app: &App, project: &Project, look: &Look) -> Option<El> {
    let (t, texts, id) = (&look.theme.t, look.texts, project.id);
    let wanted = app.setups.get(&id)?.setup.as_ref()?;
    let agreed = project.setup.as_ref() == Some(wanted);
    let (tone, state) =
        if agreed { (Tone::Success, texts.setup_agreed) } else { (Tone::Warning, texts.setup_undecided) };
    let title = text(texts.setup_commands).font(font::UI_MEDIUM).color(t.foreground).truncate().shrink();
    let title = row().w_full().gap(8.0).center_y().child(title).child(badge(look, tone, state, false));
    let why = text(texts.setup_commands_why).font(font::SMALL).color(t.muted_foreground).wrap();
    // Exactly what is shown is agreed to, so that a file that changed since then is asked about again.
    let setup = if agreed { WorktreeSetup::default() } else { wanted.clone() };
    let (words, kind) =
        if agreed { (texts.setup_revoke, Kind::Ghost) } else { (texts.setup_agree, Kind::Outline) };
    let act = Button::new(words)
        .kind(kind)
        .size(Size::Xs)
        .enabled(project.trusted)
        .build(look, move |app: &mut App| {
            app.run(Command::AgreeToSetup { project: id, setup: setup.clone() })
        });
    let part = |key: &'static str, name: &str, said: String| {
        let name = text(name.to_owned()).font(font::SMALL).color(t.muted_foreground);
        let said = text(said).font(COMMAND).color(t.foreground).wrap().wrap_anywhere();
        let said = col()
            .key("said")
            .w_full()
            .max_h(MOST)
            .px(12.0)
            .py(8.0)
            .radius(size::CONTROL_RADIUS)
            .fill(t.muted.alpha(t.muted.a * 0.4))
            .border(1.0, t.border)
            .scroll(ScrollSpec::default())
            .child(said);
        col().key(key).w_full().gap(4.0).child(name).child(said)
    };
    let parts = [
        ("after", texts.setup_after, wanted.setup.clone()),
        ("copy", texts.setup_copy, wanted.copy.join("\n")),
        ("before", texts.setup_before_removal, wanted.cleanup.clone()),
    ];
    let parts = parts.into_iter().filter(|it| !it.2.is_empty()).map(|(key, name, it)| part(key, name, it));
    let head = row()
        .key("head")
        .w_full()
        .gap(12.0)
        .center_y()
        .child(col().grow(1.0).min_w(0.0).gap(4.0).child(title).child(why))
        .child(act.key("agree"));
    Some(col().key("setup-commands").w_full().px(16.0).py(12.0).gap(12.0).child(head).children(parts))
}
