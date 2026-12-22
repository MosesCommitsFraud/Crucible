//! Agents of the registry, and the two ways to name one oneself.

use crucible_kit::{Button, Kind, Look, Size, well, working};
use crucible_proto::{ACP, AcpForm, AcpListed};
use crucible_theme::{font, icons, size};
use rune::{El, ScrollSpec, Tx, col, icon, row, text};
use rune_kit::TextInput;

use super::super::super::lines::line;
use super::fields::{field, input};
use crate::agents::adding::{Draft, Field, What, Wrong};
use crate::app::App;
use crate::emblem;
use crate::reason;

/// Those that Crucible starts itself.
const OWN: [&str; 10] = [
    "antigravity-acp",
    "claude-acp",
    "codex-acp",
    "fx",
    "grok-build",
    "kiro",
    "muse-code",
    "opencode",
    "opencode-v2",
    "pi-acp",
];

pub fn section(app: &App, draft: &Draft, look: &Look) -> El {
    match draft.what {
        What::Local | What::ById => by_hand(app, draft, look),
        _ => search(app, draft, look),
    }
}

/// How to start one that the user names.
fn by_hand(app: &App, draft: &Draft, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let local = draft.what == What::Local;
    let (title, about) = if local {
        (texts.local_command, texts.local_command_detail.replacen("{}", &app.name_of(&None), 1))
    } else {
        (texts.enter_manually, texts.enter_manually_detail.to_owned())
    };
    let words = col()
        .key("words")
        .w(0.0)
        .grow(1.0)
        .gap(2.0)
        .child(text(title).font(font::UI_MEDIUM).color(t.foreground))
        .child(text(about).font(font::SMALL).color(t.muted_foreground).wrap());
    let back = Button::new(texts.search_registry).kind(Kind::Ghost).size(Size::Xs);
    let back = back.build(look, |app: &mut App| app.search_again()).key("search-registry");
    let head = row().key("about").w_full().gap(12.0).items_start().child(words).child(back);
    let line = |at, name: &str, detail: &str, hint: &str| field(draft, look, at, (name, detail, hint));
    let wrong = |which| draft.tried && draft.wrong(&[]) == Some(which);
    let rows = if local {
        vec![line(Field::Command, texts.executable, texts.executable_detail, ""), arguments(draft, look)]
    } else {
        vec![
            line(Field::Agent, texts.registry_agent, texts.registry_agent_detail, "devin"),
            line(Field::Command, texts.executable_other, texts.executable_other_detail, texts.registry_usual),
            line(Field::Method, texts.sign_in_method, texts.sign_in_method_detail, "auto"),
        ]
    };
    let said = match () {
        () if wrong(Wrong::NoCommand) => Some(texts.executable_missing),
        () if wrong(Wrong::NoAgent) => Some(texts.agent_missing),
        () => None,
    };
    let said =
        said.map(|it| text(it).key("wrong").font(font::SMALL).color(look.theme.error).wrap().role("alert"));
    let rows = col().key("rows").w_full().gap(4.0).children(rows);
    col().key("by-hand").w_full().gap(16.0).child(head).child(rows).children(said)
}

fn arguments(draft: &Draft, look: &Look) -> El {
    let texts = look.texts;
    let add = Button::new(texts.add_argument)
        .kind(Kind::Outline)
        .size(Size::Sm)
        .glyph(&icons::PLUS)
        .sign_size(12.0)
        .build(look, App::add_argument)
        .key("more");
    let about = line(look, texts.words, Some(texts.words_detail)).key("about").child(add);
    let one = |at: usize| {
        let number = (at + 1).to_string();
        let remove = texts.remove_argument.replacen("{}", &number, 1);
        let remove = Button::sign(&icons::X, &remove)
            .kind(Kind::GhostDestructive)
            .size(Size::Xs)
            .sign_size(12.0)
            .build(look, move |app: &mut App| app.remove_argument(at))
            .key("remove");
        let edit = input(draft, look, Field::Argument(at), &texts.argument.replacen("{}", &number, 1), "");
        let edit = row().key("edit").w(0.0).grow(1.0).child(edit);
        row().key(format!("argument-{at}")).w_full().gap(6.0).center_y().child(edit).child(remove)
    };
    let list = (!draft.words.is_empty()).then(|| {
        let all = (0..draft.words.len()).map(one);
        col().key("list").w_full().px(16.0).pb(8.0).gap(8.0).children(all)
    });
    col().key("arguments").w_full().child(about).children(list)
}

fn search(app: &App, draft: &Draft, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let free = !draft.busy();
    let edit = TextInput::new(draft.get(Field::Search))
        .plain()
        .label(texts.search_registry_label)
        .placeholder(texts.search_agents)
        .text_style(font::UI)
        .width(None)
        .on_edit(|app: &mut App| app.draft_field(Field::Search))
        .on_change(|app: &mut App, _: &mut Tx| app.search_registry())
        .build(&look.theme.kit)
        .key("words");
    let sign = icon(&icons::SEARCH, 16.0).color(t.muted_foreground).a11y_hidden();
    let edit = well(look)
        .key("search")
        .w(0.0)
        .grow(1.0)
        .min_w(160.0)
        .h(28.0)
        .pl(9.0)
        .pr(4.0)
        .center_y()
        .focus_within_ring(3.0, 0.0, t.ring.alpha(t.ring.a * 0.24))
        .child(sign)
        .child(row().key("text").ml(-3.0).grow(1.0).min_w(0.0).child(edit));
    let edit = if free { edit } else { edit.opacity(0.64).inert() };
    let choose = |name: &str, kind, what: What| {
        let button = Button::new(name).kind(kind).size(Size::Sm).enabled(free);
        button.build(look, move |app: &mut App| app.draft_what(what.clone()))
    };
    let ways = [
        choose(texts.enter_manually, Kind::GhostMuted, What::ById).key("by-id"),
        choose(texts.local_command, Kind::Outline, What::Local).key("local"),
    ];
    let head = row().key("ways").w_full().gap(8.0).center_y().flex_wrap().child(edit).children(ways);
    let found = match &draft.found {
        None => {
            let said = text(texts.searching_registry).font(font::UI).color(t.muted_foreground);
            row().key("searching").w_full().min_h(80.0).center().child(said).role("status")
        }
        Some(Err(failure)) => super::trouble(&reason::said(failure, texts), look).key("unreachable"),
        Some(Ok(all)) => {
            let all: Vec<_> = all.iter().filter(|it| !OWN.contains(&it.id.as_str())).collect();
            if all.is_empty() { none(look) } else { list(app, draft, &all, look) }
        }
    };
    col().key("registry").w_full().gap(12.0).child(head).child(found)
}

fn none(look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    col()
        .key("none")
        .w_full()
        .min_h(112.0)
        .px(16.0)
        .gap(4.0)
        .center()
        .radius(size::CARD_RADIUS)
        .border(1.0, t.border)
        .role("status")
        .child(text(texts.no_agents_found).font(font::UI_MEDIUM).color(t.foreground))
        .child(text(texts.search_broader).font(font::SMALL).color(t.muted_foreground))
}

fn list(app: &App, draft: &Draft, all: &[&AcpListed], look: &Look) -> El {
    let rows = all.iter().map(|it| one(app, draft, it, look));
    let rows = col().key("rows").w_full().pr(10.0).children(rows);
    col().key("found").w_full().max_h(256.0).scroll(ScrollSpec::default()).child(rows)
}

fn one(app: &App, draft: &Draft, it: &AcpListed, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let there = it.added;
    let fetching = draft.fetching.as_deref() == Some(it.id.as_str());
    let (word, said) = match () {
        () if there => (texts.is_added, texts.is_added_already),
        () if fetching && it.form == AcpForm::Binary => (texts.is_downloading, texts.downloading_agent),
        () if fetching => (texts.is_preparing, texts.preparing_agent),
        () => (texts.add, texts.add_agent),
    };
    let id = it.id.clone();
    let said = said.replacen("{}", &it.name, 1);
    let add = Button::new(word)
        .said(&said)
        .kind(if fetching { Kind::Secondary } else { Kind::Outline })
        .size(Size::Xs)
        .enabled(!there && !draft.busy() && app.link.is_some());
    let add = if fetching { add.before(working(look, t.muted_foreground)) } else { add };
    let add = add.build(look, move |app: &mut App| app.fetch_agent(&id)).key("add");
    let page = it.website.clone().or_else(|| it.repository.clone()).map(|page| {
        Button::sign(&icons::EXTERNAL_LINK, &texts.about_agent.replacen("{}", &it.name, 1))
            .kind(Kind::GhostMuted)
            .size(Size::Xs)
            .build(look, move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&page)))
            .key("page")
    });
    let about = (!it.description.is_empty()).then(|| {
        text(it.description.clone()).key("about").font(font::SMALL).color(t.muted_foreground).truncate()
    });
    let words = col()
        .key("words")
        .w(0.0)
        .grow(1.0)
        .gap(2.0)
        .child(text(it.name.clone()).key("name").font(font::UI_MEDIUM).color(t.foreground).truncate())
        .children(about);
    let ends = row().key("ends").gap(6.0).center_y().children(page).child(add);
    let sign = emblem::agent_grey(ACP, t.muted_foreground, 24.0);
    row()
        .key(format!("agent-{}", it.id))
        .w_full()
        .py(10.0)
        .gap(12.0)
        .center_y()
        .child(sign)
        .child(words)
        .child(ends)
}
