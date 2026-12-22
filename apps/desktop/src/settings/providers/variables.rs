//! What a program finds in its environment besides what is there anyway.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::Account;
use crucible_theme::{font, icons};
use rune::{El, Tx, col, row, text};

use super::super::lines::{held, line};
use super::detail::{self, field};
use crate::agents::care::{Part, Row, fields};
use crate::app::App;

pub fn section(app: &App, account: &Account, look: &Look, head: El) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let add = Button::new(texts.add_variable)
        .kind(Kind::Outline)
        .size(Size::Sm)
        .glyph(&icons::PLUS)
        .sign_size(12.0)
        .build(look, |app: &mut App, tx: &mut Tx| app.add_variable(tx))
        .key("more");
    let about = line(look, texts.variables, Some(texts.variables_detail)).key("about").child(held(look, add));
    let known = fields(app, account);
    let rows = known.variables.iter().enumerate().map(|(at, it)| variable(app, account, look, at, it));
    let rows: Vec<_> = rows.collect();
    let list = (!rows.is_empty()).then(|| {
        let kept = known.variables.iter().any(|it| it.kept);
        let note = if kept { texts.secrets_kept } else { texts.secrets_apart };
        let note = text(note).key("note").font(font::SMALL).color(t.muted_foreground).wrap();
        col().key("list").w_full().px(16.0).pb(20.0).gap(8.0).children(rows).child(note)
    });
    let rows = col().key("variables").w_full().child(about).children(list);
    detail::section(look, "environment", head, vec![rows])
}

fn variable(app: &App, account: &Account, look: &Look, at: usize, known: &Row) -> El {
    /// Stands for what the daemon keeps.
    const HIDDEN: &str = "••••••••";
    let (t, texts) = (&look.theme.t, look.texts);
    let number = at + 1;
    let named = known.name.text.trim();
    let said = if named.is_empty() { number.to_string() } else { named.to_owned() };
    let name =
        field(app, account, look, Part::Variable(at), &format!("{} {number}", texts.name), "VARIABLE_NAME");
    // One that is kept can only be named anew along with its value.
    let name = if known.kept { row().key("held").opacity(0.5).inert().child(name.grow(1.0)) } else { name };
    let hint = if known.kept { HIDDEN } else { texts.value };
    let value = field(app, account, look, Part::Value(at), &format!("{} {number}", texts.value), hint);
    let remove = Button::sign(&icons::X, texts.remove)
        .said(&format!("{}: {said}", texts.remove))
        .kind(Kind::GhostDestructive)
        .size(Size::Xs)
        .sign_size(12.0)
        .build(look, move |app: &mut App| app.remove_variable(at))
        .key("remove")
        .mx(-2.0);
    let (glyph, state) =
        if known.secret { (&icons::LOCK, texts.is_secret) } else { (&icons::LOCK_OPEN, texts.is_plain) };
    let secret = Button::sign(glyph, state)
        .said(&format!("{}: {said}", texts.is_secret))
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .sign_size(12.0)
        .enabled(!known.kept)
        .build(look, move |app: &mut App| app.hide_variable(at))
        .checked(known.secret)
        .key("secret")
        .mx(-2.0);
    let edge = if known.wrong() { t.destructive } else { t.border };
    let line = |key: &str, field: El, button: El| {
        let button = row().key("side").h(28.0).center_y().child(button);
        row().key(key.to_owned()).w_full().gap(6.0).child(field.grow(1.0).min_w(0.0)).child(button)
    };
    let both = col()
        .key(format!("variable-{at}"))
        .w_full()
        .padding(9.0)
        .gap(6.0)
        .radius(8.0)
        .border(1.0, edge)
        .child(line("name", name, remove))
        .child(line("value", value, secret));
    held(look, both).key(format!("variable-place-{at}")).w_full()
}
