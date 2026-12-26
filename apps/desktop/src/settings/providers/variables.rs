//! What a program finds in its environment besides what is there anyway.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::Account;
use crucible_theme::{font, icons, size};
use rune::{El, TextStyle, Tx, col, row, text};

use super::super::lines::{held, line};
use super::super::secrets::source;
use super::detail::{self, field};
use crate::agents::care::{Part, Row, fields};
use crate::app::App;

pub fn section(app: &App, account: &Account, look: &Look, head: El, layer: &mut Vec<El>) -> El {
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
    let rows = known.variables.iter().enumerate().map(|(at, it)| variable(app, account, look, at, it, layer));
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

fn variable(app: &App, account: &Account, look: &Look, at: usize, known: &Row, layer: &mut Vec<El>) -> El {
    /// Stands for what the daemon keeps.
    const HIDDEN: &str = "••••••••";
    const NOTE: TextStyle = TextStyle { size: 11.0, line_height: 16.0, ..font::SMALL };
    let (t, texts) = (&look.theme.t, look.texts);
    let number = at + 1;
    let named = known.name.text.trim();
    let said = if named.is_empty() { number.to_string() } else { named.to_owned() };
    let name =
        field(app, account, look, Part::Variable(at), &format!("{} {number}", texts.name), "VARIABLE_NAME");
    // One that is kept can only be named anew along with its value.
    let name =
        if known.kept { row().key("held").opacity(size::OFF).inert().child(name.grow(1.0)) } else { name };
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
    let source = (known.secret && source::offered(app, known.store.as_deref())).then(|| {
        let label = format!("{} {number}", texts.value);
        let choose = move |app: &mut App, store, tx: &mut Tx| app.choose_secret_source(at, store, tx);
        source::pick(
            app,
            look,
            format!("variable-source-{at}"),
            &label,
            known.store.as_deref(),
            choose,
            layer,
        )
    });
    let edge = if known.wrong() { t.destructive } else { t.border };
    let line = |key: &str, field: El, more: Option<El>, button: Option<El>| {
        let button = button.map(|it| row().key("side").h(28.0).center_y().child(it));
        let field = field.grow(1.0).min_w(0.0);
        row().key(key.to_owned()).w_full().gap(6.0).child(field).children(more).children(button)
    };
    let (value, secret) = match known.from() {
        None => (value, Some(secret)),
        Some(from) => {
            let label = texts.secret_reference_of.replacen("{}", &format!("{} {number}", texts.value), 1);
            let place = field(app, account, look, Part::Place(at), &label, "op://vault/item/field");
            // What is not kept yet cannot be asked for.
            let setup = account.setup.as_deref();
            let there = setup.is_some_and(|it| it.variables.iter().any(|it| it.from.as_ref() == Some(&from)));
            (place, there.then(|| source::check(app, look, from, &said)))
        }
    };
    let wrong = known.misplaced().then(|| {
        text(texts.bad_secret_reference).key("wrong").font(NOTE).color(look.theme.error).wrap().role("alert")
    });
    let both = col()
        .key(format!("variable-{at}"))
        .w_full()
        .padding(9.0)
        .gap(6.0)
        .radius(8.0)
        .border(1.0, edge)
        .child(line("name", name, source, Some(remove)))
        .child(line("value", value, None, secret))
        .children(wrong);
    held(look, both).key(format!("variable-place-{at}")).w_full()
}
