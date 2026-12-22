//! Models that the agent does not name itself: the field that adds one, and what can be changed about it.

use crucible_kit::{Button, Kind, Look, Size, ground};
use crucible_proto::{Account, Extra, Model, Offer};
use crucible_theme::{font, icons};
use rune::{El, Key, KeyEvent, TextEdit, TextStyle, Tx, col, row, text};
use rune_kit::TextInput;

use super::super::lines::List;
use crate::agents::models::{ADDING, Draft, LONGEST, NAMING, Wrong};
use crate::app::App;
use crate::picker::{Group, effort_name};

/// Of the numbers in front of the options.
const NUMBER: f32 = 56.0;

fn field(
    typed: &TextEdit,
    label: &str,
    hint: &str,
    edit: impl Fn(&mut App) -> &mut TextEdit + 'static,
) -> TextInput {
    TextInput::new(typed).label(label).placeholder(hint).width(None).on_edit(edit)
}

fn framed(look: &Look, field: TextInput) -> El {
    let mut kit = look.theme.kit.clone();
    kit.c.text_faint = look.theme.t.placeholder;
    field.build(&kit).h(28.0).fill(ground(look)).border(1.0, look.theme.t.input)
}

fn small(look: &Look, said: impl Into<String>) -> El {
    text(said.into()).font(font::SMALL).color(look.theme.t.muted_foreground).wrap()
}

/// What is wrong with what was typed.
fn wrong(look: &Look, it: Wrong) -> El {
    let texts = look.texts;
    let said = match it {
        Wrong::Nothing => texts.custom_nothing.to_owned(),
        Wrong::Known => texts.custom_known.to_owned(),
        Wrong::Kept => texts.custom_kept.to_owned(),
        Wrong::Long => texts.custom_long.replacen("{}", &LONGEST.to_string(), 1),
        // How hard it thinks is always the first of its options.
        Wrong::NoChoice => texts.option_empty.replacen("{}", "1", 1),
        Wrong::NoValue => texts.option_unnamed.replacen("{}", "1", 1),
        Wrong::Twice => texts.option_twice.replacen("{}", "1", 1),
    };
    small(look, said).key("wrong").color(look.theme.t.destructive).role("alert")
}

/// Below the list, while another one is added.
pub fn adding(app: &App, account: &Account, look: &Look) -> Option<El> {
    let texts = look.texts;
    let custom = &app.agents.custom;
    let typed = custom.adding.as_ref()?;
    let hint = match account.provider.as_str() {
        "claude" => "claude-sonnet-5",
        "codex" => "gpt-6.7-codex-ultra-preview",
        "opencode" => "openai/gpt-5",
        "pi" => "anthropic/claude-sonnet-5",
        _ => "model-slug",
    };
    let field = field(typed, texts.add_custom, hint, App::custom_field)
        .on_change(|app: &mut App, _: &mut Tx| app.agents.custom.wrong = None)
        .on_submit(|app: &mut App, _| app.add_custom())
        .on_key_preview(|app: &mut App, key: &KeyEvent, _: &mut Tx| {
            let stops = key.key == Key::Escape;
            if stops {
                app.stop_custom();
            }
            stops
        });
    let field = framed(look, field).key(ADDING).w(0.0).grow(1.0).min_w(160.0);
    let add = Button::new(texts.add).size(Size::Sm).build(look, App::add_custom).key("add");
    let cancel = Button::new(texts.cancel).kind(Kind::Ghost).size(Size::Sm);
    let cancel = cancel.build(look, App::stop_custom).key("cancel");
    let line = row().key("line").w_full().gap(8.0).center_y().child(field).child(add).child(cancel);
    let wrong = custom.wrong.map(|it| wrong(look, it));
    Some(col().key("adding").w_full().px(8.0).mt(12.0).gap(8.0).child(line).children(wrong))
}

/// The most that a model of the agent offers of each kind. That is what one can be told of here.
fn known(account: &Account) -> (Vec<String>, Vec<Offer>) {
    let models = || account.models.iter().filter(|it| !it.custom);
    let efforts = models().map(|it| it.efforts_in(account)).max_by_key(|it| it.len());
    let efforts = efforts.unwrap_or(&account.capabilities.efforts).to_vec();
    let offer = |extra| {
        let offers = models().flat_map(|it| &it.offers).filter(move |it| it.extra == extra);
        offers.max_by_key(|it| it.choices.len()).filter(|it| !it.choices.is_empty()).cloned()
    };
    (efforts, [Extra::Speed, Extra::Thinking, Extra::Window].into_iter().filter_map(offer).collect())
}

/// Below its line, while it is changed.
pub fn editor(app: &App, account: &Account, model: &Model, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let draft = app.agents.custom.editing.as_ref().filter(|it| model.custom && it.id == model.id)?;
    let name = keyed(field(&draft.name, texts.display_name, &draft.id, App::draft_name));
    let name = framed(look, name).key(NAMING).w_full().max_w(288.0);
    let name =
        col().key("name").w_full().gap(4.0).child(small(look, texts.display_name).a11y_hidden()).child(name);

    let from: Vec<&Model> = account
        .models
        .iter()
        .filter(|it| !it.custom && !(it.efforts_in(account).is_empty() && it.offers.is_empty()))
        .collect();
    let copy = (!from.is_empty()).then(|| {
        let names: Vec<&str> = from.iter().map(|it| it.name.as_str()).collect();
        let ids: Vec<String> = from.iter().map(|it| it.id.clone()).collect();
        let shown = text(texts.copy_from).font(font::UI).color(t.foreground).a11y_hidden();
        let list = List {
            key: "copy-from".into(),
            name: texts.copy_from_model,
            choices: &names,
            chosen: None,
            wide: 176.0,
            picture: Some(shown),
        };
        list.build(app, look, layer, move |app: &mut App, at, _: &mut Tx| {
            if let Some(id) = ids.get(at) {
                app.copy_options(id);
            }
        })
    });
    let head = row()
        .key("head")
        .w_full()
        .gap(8.0)
        .center_y()
        .justify_between()
        .flex_wrap()
        .child(small(look, texts.composer_options).shrink())
        .children(copy);

    let (efforts, offers) = known(account);
    let mut cards = Vec::new();
    cards.extend(draft.efforts.as_ref().map(|it| thinking(it, look)));
    let first = cards.len();
    cards.extend(draft.offers.iter().enumerate().map(|(at, it)| offered(it, first + at + 1, look)));
    let none = cards.is_empty().then(|| {
        small(look, texts.no_custom_options)
            .key("none")
            .color(t.muted_foreground.alpha(t.muted_foreground.a * 0.7))
    });
    let more = |key: &str, name: &str, add: Box<dyn Fn(&mut App)>| {
        let button =
            Button::new(name).glyph(&icons::PLUS).sign_size(12.0).kind(Kind::GhostMuted).size(Size::Xs);
        button.build(look, move |app: &mut App| add(app)).key(format!("more-{key}"))
    };
    let mut others = Vec::new();
    if draft.efforts.is_none() && !efforts.is_empty() {
        let add = move |app: &mut App| {
            let efforts = efforts.iter().map(TextEdit::new).collect();
            app.change_custom(|it| it.efforts = Some(efforts));
        };
        others.push(more("effort", texts.reasoning, Box::new(add)));
    }
    for it in offers.into_iter().filter(|it| draft.offers.iter().all(|has| has.extra != it.extra)) {
        let group = Group { extra: Some(it.extra), choices: Vec::new() };
        let add = move |app: &mut App| {
            let it = it.clone();
            app.change_custom(|draft| draft.offers.push(it));
        };
        others.push(more(group.key(), group.title(texts), Box::new(add)));
    }
    let others = (!others.is_empty())
        .then(|| row().key("others").w_full().gap(4.0).flex_wrap().ml(-8.0).children(others));
    let options =
        col().key("options").w_full().gap(8.0).child(head).children(none).children(cards).children(others);

    let save = Button::new(texts.save).size(Size::Sm).build(look, App::save_custom).key("save");
    let cancel = Button::new(texts.cancel).kind(Kind::Ghost).size(Size::Sm);
    let cancel = cancel.build(look, |app: &mut App| app.agents.custom.editing = None).key("cancel");
    let editor = col()
        .key("custom-editor")
        .w_full()
        .gap(12.0)
        .padding(12.0)
        .radius(6.0)
        .fill(t.muted.alpha(t.muted.a * 0.2))
        .border(1.0, t.border)
        .child(name)
        .child(options)
        .children(draft.wrong.map(|it| wrong(look, it)))
        .child(row().key("acts").gap(8.0).child(save).child(cancel));
    Some(col().key(format!("edit-{}", model.id)).w_full().px(8.0).pt(4.0).pb(8.0).child(editor))
}

/// Enter keeps what is typed, Escape gives it up.
fn keyed(field: TextInput) -> TextInput {
    field.on_submit(|app: &mut App, _| app.save_custom()).on_key_preview(
        |app: &mut App, key: &KeyEvent, _: &mut Tx| {
            key.key == Key::Escape && app.agents.custom.editing.take().is_some()
        },
    )
}

/// The frame of an option, and the button that takes it away.
fn card(
    look: &Look,
    (number, key): (usize, &str),
    name: &str,
    choices: Option<El>,
    remove: impl Fn(&mut Draft) + 'static,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let numbered = |it: &str| it.replacen("{}", &number.to_string(), 1);
    let tiny = |it: String| text(it).font(font::TINY).color(t.muted_foreground);
    let said = numbered(texts.remove_option);
    let remove = away(look, &said, move |app: &mut App| app.change_custom(|it| remove(it))).key("remove");
    let line = row()
        .key("line")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(row().w(NUMBER).child(tiny(numbered(texts.option_number))))
        .child(text(name.to_owned()).key("name").font(font::SMALL).color(t.foreground).grow(1.0).w(0.0))
        .child(remove);
    col()
        .key(format!("option-{key}"))
        .w_full()
        .gap(8.0)
        .padding(10.0)
        .radius(6.0)
        .border(1.0, t.border.alpha(t.border.a * 0.6))
        .fill(t.background.alpha(t.background.a * 0.4))
        .child(line)
        .children(choices)
}

fn away(look: &Look, said: &str, act: impl Fn(&mut App) + 'static) -> El {
    Button::sign(&icons::X, said).kind(Kind::GhostMuted).size(Size::Xs).sign_size(12.0).build(look, act)
}

/// How hard it can be told to think, each with the name that is shown for it.
fn thinking(efforts: &[TextEdit], look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let value = TextStyle { size: 12.0, ..font::CODE };
    let choice = |(at, typed): (usize, &TextEdit)| {
        let field = field(typed, texts.choice_value, texts.choice_hint, move |app| app.draft_effort(at));
        let field = framed(look, keyed(field).text_style(value)).key("value").w(112.0);
        let said = typed.text.trim();
        let said = if said.is_empty() { String::new() } else { effort_name(Some(said), texts) };
        let said = text(said).key("said").font(font::SMALL).color(t.muted_foreground).truncate();
        let remove = away(look, texts.remove_choice, move |app: &mut App| {
            app.change_custom(|it| {
                drop(it.efforts.as_mut().filter(|it| at < it.len()).map(|it| it.remove(at)))
            });
        });
        row()
            .key(format!("choice-{at}"))
            .w_full()
            .gap(8.0)
            .center_y()
            .child(field)
            .child(said.grow(1.0).w(0.0))
            .child(remove.key("remove"))
    };
    let add = Button::new(texts.add_choice)
        .glyph(&icons::PLUS)
        .sign_size(12.0)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .build(look, |app: &mut App| {
            app.change_custom(|it| it.efforts.get_or_insert_default().push(TextEdit::default()))
        })
        .key("add")
        .ml(-8.0);
    let choices = col().key("choices").w_full().pl(NUMBER + 8.0).gap(6.0).items_start();
    let choices = choices.children(efforts.iter().enumerate().map(choice)).child(add);
    card(look, (1, "effort"), texts.reasoning, Some(choices), |it| it.efforts = None)
}

/// Something else it can be told, as a model of the agent offers it.
fn offered(offer: &Offer, number: usize, look: &Look) -> El {
    let group = Group { extra: Some(offer.extra), choices: Vec::new() };
    let extra = offer.extra;
    // One choice alone is only on or off.
    let choices = (offer.choices.len() > 1).then(|| {
        let names: Vec<&str> = offer.choices.iter().map(|it| it.name.as_str()).collect();
        row().w_full().pl(NUMBER + 8.0).child(small(look, names.join(" · ")))
    });
    let remove = move |it: &mut Draft| it.offers.retain(|it| it.extra != extra);
    card(look, (number, group.key()), group.title(look.texts), choices, remove)
}
