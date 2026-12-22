//! The card in which the user gives an agent something secret.

use crucible_kit::{Button, Kind, Look, Size, Texts, ground};
use crucible_proto::{Answer, Request, RequestId, RequestKind, SecretField, SecretWish};
use crucible_theme::{font, icons, size};
use rune::{El, InlineAlign, InlineBox, Link, LiveRegion, Span, Tx, col, icon, rich, row, text};
use rune_kit::{Placement, Popover, TextInput};

use super::{Filled, Problem, reason};
use crate::app::App;
use crate::browser::visits::host;
use crate::reason as failures;
use crate::settings::secret_source as source;

const NOTE: f32 = 320.0;
/// How narrow the single field gets before the buttons go below it.
const FIELD: f32 = 160.0;
const FIELD_NAMED: f32 = 288.0;

pub fn card(app: &App, look: &Look, request: &Request) -> El {
    let RequestKind::Secret(wish) = &request.kind else { return col() };
    let (t, id) = (&look.theme.t, request.id);
    let head = row()
        .key("head")
        .w_full()
        .min_h(36.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .child(icon(&icons::KEY_ROUND, size::ICON).color(t.warning).a11y_hidden())
        .child(
            text(wish.label.clone())
                .key("title")
                .font(font::UI_MEDIUM)
                .color(t.foreground)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(note(app, look, id, wish, &mut Vec::new()));
    let filled = app.wishes.of(id);
    let single = wish.fields.is_empty();
    let inputs = wish.inputs();
    let fields = (!single).then(|| {
        let all = inputs.iter().enumerate().map(|(at, it)| named(app, look, id, at, it));
        col().key("fields").w_full().gap(8.0).children(all)
    });
    let value = single.then(|| match filled.filter(|it| it.store.is_some()) {
        Some(filled) => place(look, id, wish, filled),
        None => input(app, look, id, 0, &inputs[0], variable(&wish.label)),
    });
    let least = if variable(&wish.label).is_some() { FIELD_NAMED } else { FIELD };
    let value = value.map(|it| it.grow(1.0).min_w(least));
    let from = from(app, look, id, wish, &mut Vec::new());
    let what = row().key("what").grow(1.0).min_w(least).gap(6.0).center_y().children(from).children(value);
    let what = single.then_some(what);
    let line = row().key("line").w_full().flex_wrap().gap(6.0).center_y().justify_end();
    let line = line.children(what).child(buttons(app, look, id));
    let body = col()
        .key("body")
        .w_full()
        .gap(10.0)
        .px(10.0)
        .pt(8.0)
        .pb(10.0)
        .radius(size::CONTROL_RADIUS)
        .fill(t.background)
        .border(1.0, t.border)
        .children(why(look, wish))
        .children(fields)
        .child(line)
        .children(filled.and_then(|it| problem(look, it)));
    col()
        .key(format!("request-{id}"))
        .role("group")
        .label(wish.label.clone())
        .w_full()
        .padding(4.0)
        .radius(size::CARD_RADIUS)
        .fill(t.card)
        .border(1.0, t.border.alpha(t.border.a * 0.6))
        .child(head)
        .child(body)
}

/// What the card shows above the window.
pub fn menus(app: &App, look: &Look, request: &Request, layer: &mut Vec<El>) {
    if let RequestKind::Secret(wish) = &request.kind {
        drop(note(app, look, request.id, wish, layer));
        drop(from(app, look, request.id, wish, layer));
    }
}

/// Who gets to see it, in short, and in full once it is pressed.
fn note(app: &App, look: &Look, id: RequestId, wish: &SecretWish, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let open = app.wishes.of(id).is_some_and(|it| it.noted);
    let trigger = Button::new(texts.secret_access)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .glyph(&icons::SHIELD_CHECK)
        .build(look, move |app: &mut App| app.wishes.of_mut(id).noted ^= true)
        .key("access")
        .expanded(open);
    let said = if wish.fields.is_empty() { texts.keys_kept_apart } else { texts.secrets_kept_apart };
    let title = text(wish.label.clone()).key("title").font(font::UI_MEDIUM).color(t.foreground);
    let said = text(said).key("note").font(font::SMALL).color(t.muted_foreground).wrap();
    let inside = col().w_full().px(12.0).py(8.0).gap(4.0).child(title.wrap().wrap_anywhere()).child(said);
    Popover::new(format!("secret-access-{id}"))
        .trigger(trigger)
        .label(&wish.label)
        .open(open)
        .on_close(move |app: &mut App| app.wishes.of_mut(id).noted = false)
        .close_on_escape(true)
        .placement(Placement::TopEnd)
        .gutter(4.0)
        .padding(0.0)
        .width(NOTE)
        .child(inside)
        .build(&look.theme.kit, layer)
}

fn why(look: &Look, wish: &SecretWish) -> Option<El> {
    const SIGN: f32 = 14.0;
    let t = &look.theme.t;
    let reason::Parts { before, link, after } = reason::parts(&wish.reason, wish.url.as_deref());
    if before.is_empty() && link.is_none() {
        return None;
    }
    let shown = |it: El| {
        it.key("why").w_full().px(4.0).font(font::UI).color(t.muted_foreground).wrap().wrap_anywhere()
    };
    let Some(link) = link else { return Some(shown(text(before)).selectable(true)) };
    let there = host(link);
    let (from, to) = (before.len(), before.len() + there.len());
    let span = Span::new(from, to).weight(500.0).color(t.foreground).underline(t.foreground);
    let sign = icon(&icons::ARROW_UP_RIGHT, SIGN).color(t.foreground).a11y_hidden();
    let slot = InlineBox::new(SIGN + 2.0, SIGN).align(InlineAlign::TextCenter);
    let said = rich(format!("{before}{there}{after}"), vec![span])
        .link(Link::new(from..to, link))
        .on_link(|app: &mut App, url, tx| app.open_outside(url, tx))
        .inline(to, slot, sign)
        .help(link.to_owned());
    Some(shown(said).selectable(true))
}

/// Typed here or read from a password manager, which only holds single values.
fn from(app: &App, look: &Look, id: RequestId, wish: &SecretWish, layer: &mut Vec<El>) -> Option<El> {
    let chosen = app.wishes.of(id).and_then(|it| it.store.as_deref());
    // Those of this computer are of no use elsewhere.
    let offered = app.elsewhere().is_none() && source::offered(app, chosen);
    (wish.fields.is_empty() && offered).then(|| {
        let choose = move |app: &mut App, store, _: &mut Tx| {
            let filled = app.wishes.of_mut(id);
            (filled.store, filled.problem) = (store, None);
        };
        source::pick(app, look, format!("secret-source-{id}"), &wish.label, chosen, choose, layer)
    })
}

/// The name of a variable, the only kind of label that is worth saying again before the value.
fn variable(label: &str) -> Option<&str> {
    let fits = |it: char| it.is_ascii_uppercase() || it.is_ascii_digit() || it == '_';
    let begins = label.starts_with(|it: char| it.is_ascii_uppercase() || it == '_');
    (begins && label.len() <= 48 && label.chars().all(fits)).then_some(label)
}

fn prefix(look: &Look, name: &str) -> El {
    let ink = look.theme.t.muted_foreground;
    let name = text(name.to_owned()).key("words").font(look.theme.fonts.code).color(ink).truncate();
    row().key("prefix").gap(12.0).center_y().child(name.max_w(200.0)).child(
        // The line between the name and the value.
        col().w(1.0).h(18.0).fill(look.theme.t.border),
    )
}

fn named(app: &App, look: &Look, id: RequestId, at: usize, field: &SecretField) -> El {
    let said = label(look.texts, field);
    let said = text(said).key("name").px(4.0).font(font::SMALL_MEDIUM).color(look.theme.t.muted_foreground);
    let input = input(app, look, id, at, field, None);
    col().key(format!("field-{at}")).w_full().gap(4.0).child(said.wrap().wrap_anywhere()).child(input)
}

fn label(texts: &Texts, field: &SecretField) -> String {
    match field.optional {
        true => texts.optional_field.replacen("{}", &field.label, 1),
        false => field.label.clone(),
    }
}

fn input(app: &App, look: &Look, id: RequestId, at: usize, field: &SecretField, before: Option<&str>) -> El {
    let texts = look.texts;
    let filled = app.wishes.of(id);
    let seen = filled.is_some_and(|it| it.seen.contains(&field.name));
    let sending = filled.is_some_and(|it| it.sending);
    let edit = filled.and_then(|it| it.values.get(&field.name)).unwrap_or(&app.wishes.blank);
    let hint = match &field.placeholder {
        Some(hint) => hint,
        None if field.name.is_empty() => texts.paste_secret,
        None => "",
    };
    let name = field.name.clone();
    let mut input = TextInput::new(edit)
        .label(label(texts, field))
        .placeholder(hint)
        .width(None)
        .disabled(sending)
        .on_edit(move |app: &mut App| app.wishes.of_mut(id).values.entry(name.clone()).or_default())
        .on_change(move |app: &mut App, _: &mut Tx| app.wishes.of_mut(id).problem = None)
        .on_submit(move |app: &mut App, _| app.give_secret(id));
    if let Some(before) = before {
        input = input.leading(prefix(look, before));
    }
    if !field.plain {
        let name = field.name.clone();
        let glyph = if seen { &icons::EYE_OFF } else { &icons::EYE };
        let says = texts.show_key.replacen("{}", &field.label, 1);
        let see = Button::sign(glyph, &says).kind(Kind::Ghost).size(Size::Xs).on(seen).enabled(!sending);
        let see = see.build(look, move |app: &mut App| {
            let seen = &mut app.wishes.of_mut(id).seen;
            if !seen.remove(&name) {
                seen.insert(name.clone());
            }
        });
        input = input.trailing(see.key("see"));
        if !seen {
            input = input.secure();
        }
    }
    drawn(look, input).key(format!("secret-field-{at}"))
}

fn drawn(look: &Look, input: TextInput) -> El {
    let t = &look.theme.t;
    let mut kit = look.theme.kit.clone();
    kit.c.text_faint = t.placeholder;
    input.build(&kit).w_full().fill(ground(look)).border(1.0, t.input)
}

fn place(look: &Look, id: RequestId, wish: &SecretWish, filled: &Filled) -> El {
    let mut input = TextInput::new(&filled.place)
        .label(wish.label.clone())
        .placeholder("op://vault/item/field")
        .width(None)
        .disabled(filled.sending)
        .on_edit(move |app: &mut App| &mut app.wishes.of_mut(id).place)
        .on_change(move |app: &mut App, _: &mut Tx| app.wishes.of_mut(id).problem = None)
        .on_submit(move |app: &mut App, _| app.give_secret(id));
    if let Some(name) = variable(&wish.label) {
        input = input.leading(prefix(look, name));
    }
    drawn(look, input).key("secret-place")
}

fn buttons(app: &App, look: &Look, id: RequestId) -> El {
    let texts = look.texts;
    let sending = app.wishes.of(id).is_some_and(|it| it.sending);
    let save = Button::new(texts.save_secret).kind(Kind::Main).enabled(app.can_give(id));
    let decline = Button::new(texts.decline).kind(Kind::GhostMuted).enabled(!sending);
    let no = move |app: &mut App| app.answer(id, Answer::Deny { reason: String::new() });
    row()
        .key("buttons")
        .gap(4.0)
        .center_y()
        .child(save.build(look, move |app: &mut App| app.give_secret(id)).key("save"))
        .child(decline.build(look, no).key("no"))
}

fn problem(look: &Look, filled: &Filled) -> Option<El> {
    let texts = look.texts;
    let said = match filled.problem.as_ref()? {
        Problem::Misplaced => texts.bad_secret_reference.to_owned(),
        // Only what is read from elsewhere fails for a reason that the user can do something about.
        Problem::Failed(failure) if filled.store.is_some() => failures::said(failure, texts),
        Problem::Failed(_) => texts.secret_not_given.to_owned(),
    };
    let said = text(said).key("problem").px(4.0).font(font::SMALL).color(look.theme.error).wrap();
    Some(said.role("alert").live_region(LiveRegion::Assertive))
}
