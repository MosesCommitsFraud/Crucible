//! Who a new account is, and how it starts.

use crucible_kit::{Look, ground};
use crucible_theme::{font, size};
use rune::{Cursor, El, TextStyle, Tx, col, row, text};
use rune_kit::TextInput;

use super::super::super::lines::{line, line_noted};
use super::super::coloring;
use crate::agents::adding::{Draft, Field, NEW, What, Wrong};
use crate::app::App;
use crate::usage::provider_name;

const WIDE: f32 = 224.0;

pub fn input(draft: &Draft, look: &Look, field: Field, label: &str, hint: &str) -> El {
    let mut kit = look.theme.kit.clone();
    kit.c.text_faint = look.theme.t.placeholder;
    let edit = TextInput::new(draft.get(field))
        .label(label)
        .placeholder(hint)
        .width(None)
        .on_edit(move |app: &mut App| app.draft_field(field))
        .on_change(move |app: &mut App, _: &mut Tx| app.draft_typed(field))
        .on_submit(App::next_step_of_adding);
    edit.build(&kit).key(field.key()).w_full().h(28.0).fill(ground(look)).border(1.0, look.theme.t.input)
}

/// One with its name, what it is for and what stands in it while it is empty.
pub fn field(draft: &Draft, look: &Look, field: Field, (name, detail, hint): (&str, &str, &str)) -> El {
    let edit = row().key("field").w(WIDE).child(input(draft, look, field, name, hint));
    line(look, name, Some(detail)).key(format!("line-{}", field.key())).child(edit)
}

pub fn identity(app: &App, draft: &Draft, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let head = match &draft.what {
        What::Listed(it) => {
            let leads = |key: &str, name: &str, said: &str, to: &Option<String>| {
                let to = to.clone()?;
                let said = said.replacen("{}", &it.name, 1);
                Some(link(look, key, (name, said), to))
            };
            let links = [
                leads("docs", texts.kind_docs, texts.open_docs_of, &it.website),
                leads("source", texts.agent_source, texts.open_source_of, &it.repository),
            ];
            let form = match it.form {
                crucible_proto::AcpForm::Binary => "binary",
                crucible_proto::AcpForm::Npx => "npx",
                crucible_proto::AcpForm::Uvx => "uvx",
            };
            let words = col()
                .key("words")
                .w(0.0)
                .grow(1.0)
                .gap(2.0)
                .child(text(it.name.clone()).font(font::UI_MEDIUM).color(t.foreground).truncate())
                .child(text(format!("v{} · {form}", it.version)).font(font::SMALL).color(t.muted_foreground));
            let links = row().key("links").gap(8.0).children(links.into_iter().flatten());
            let line = t.border.alpha(t.border.a * 0.7);
            let head = row().key("chosen").w_full().pb(12.0).gap(12.0).items_start();
            Some(head.border_sides([0.0, 0.0, 1.0, 0.0], line).child(words).child(links))
        }
        _ => None,
    };
    let wrong = draft.wrong(&app.accounts).filter(|_| draft.tried);
    let id = draft.get(Field::Id).text.trim().to_owned();
    let of_name = matches!(wrong, Some(Wrong::Name));
    let said = wrong.map(|it| match it {
        Wrong::Name => texts.account_name_taken.to_owned(),
        Wrong::NoId => texts.id_missing.to_owned(),
        Wrong::LongId => texts.id_too_long.to_owned(),
        Wrong::Taken => texts.id_taken.replacen("{}", &id, 1),
        _ => texts.id_wrong.to_owned(),
    });
    let one = |at: Field, name: &str, detail: &str, hint: &str, wrong: Option<String>| {
        let edit = row().key("field").w(WIDE).child(input(draft, look, at, name, hint));
        let said = wrong
            .map(|it| text(it).key("wrong").font(font::SMALL).color(look.theme.error).wrap().role("alert"));
        let words = line_noted(look, name, Some(detail), None, None).key("line").child(edit);
        col()
            .key(format!("line-{}", at.key()))
            .w_full()
            .child(words)
            .children(said.map(|it| it.px(16.0).pb(8.0)))
    };
    let (of_label, of_id) = if of_name { (said, None) } else { (None, said) };
    let label = one(Field::Label, texts.label, texts.label_detail, texts.label_hint, of_label);
    let hint = format!("{}_work", draft.what.provider());
    let id = one(Field::Id, texts.instance_id, texts.instance_id_detail, &hint, of_id);
    let named = draft.get(Field::Label).text.trim();
    let named =
        if named.is_empty() { draft.chosen(&app.accounts, texts.local_acp) } else { named.to_owned() };
    let color = coloring::pick(app, NEW, &named, rune::hex(&draft.color), look, layer);
    let color = line(look, texts.accent, Some(texts.accent_detail)).key("color").child(color);
    let rows = col().key("rows").w_full().gap(4.0).child(label).child(id).child(color);
    col().key("identity").w_full().gap(16.0).children(head).child(rows)
}

pub fn config(app: &App, draft: &Draft, look: &Look) -> El {
    let texts = look.texts;
    let provider = draft.what.provider();
    let usual = provider_name(provider, look);
    let set_up = app.accounts.iter().any(|it| it.id == provider && it.setup.is_some());
    if !set_up {
        let said = text(texts.nothing_to_configure).key("nothing").font(font::UI);
        return said.color(look.theme.t.muted_foreground).wrap();
    }
    let program = texts.program_path_detail.replacen("{}", &usual, 1);
    let command = crate::agents::care::command(provider);
    let arguments = match provider {
        "codex" => texts.codex_arguments_detail,
        _ => texts.arguments_detail,
    };
    let hint = if provider == "claude" { texts.claude_arguments_hint } else { "" };
    let first = field(draft, look, Field::Program, (texts.program_path, &program, command));
    let shadow = (provider == "codex").then(|| {
        field(draft, look, Field::Shadow, (texts.shadow_home, texts.shadow_home_detail, "~/.codex-personal"))
    });
    let last = field(draft, look, Field::Arguments, (texts.arguments, arguments, hint));
    col().key("config").w_full().gap(4.0).child(first).children(shadow).child(last)
}

/// A word that leads to the web.
fn link(look: &Look, key: &str, (name, said): (&str, String), to: String) -> El {
    const WORD: TextStyle = TextStyle { size: 11.0, line_height: 16.0, ..font::SMALL };
    let t = &look.theme.t;
    let word = text(name.to_owned()).font(WORD).color(t.muted_foreground).group_color(t.foreground);
    row()
        .key(key.to_owned())
        .h(size::TARGET)
        .min_w(size::TARGET)
        .my(-4.0)
        .center()
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("link")
        .label(said)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .radius(size::SMALL_RADIUS)
        .child(word)
        .on_press(move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&to)))
}
