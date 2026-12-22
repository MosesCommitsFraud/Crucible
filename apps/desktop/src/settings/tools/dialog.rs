//! The dialog that sets up a server, changes one, or takes one over from an agent.

use crucible_kit::{Button, Kind, Look, Size, ground};
use crucible_theme::{font, icons, size};
use rune::{El, TextEdit, Tx, col, row, spacer, text};
use rune_kit::{Checkbox, SegmentedControl, TextArea, TextInput};

use crate::agents::care::Row;
use crate::app::App;
use crate::commit::message::framed;
use crate::mcp::{Client, Form, Way, Wrong};
use crate::reason;
use crate::sheet::Sheet;

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(form) = &app.set_up.form else { return };
    let texts = look.texts;
    let old = form.begun_as();
    let (title, act) = match form.way {
        Way::New => (texts.mcp_new.to_owned(), texts.mcp_add),
        Way::Edit => (texts.mcp_edit.replacen("{}", old, 1), texts.save),
        Way::Import(_) => (texts.mcp_take_named.replacen("{}", old, 1), texts.mcp_add),
    };
    let project = form.project.and_then(|it| app.state.projects.get(&it));
    let why = match (&form.way, project) {
        (Way::Import(_), None) => texts.mcp_import_why.to_owned(),
        (_, Some(project)) => texts.mcp_new_there.replacen("{}", &project.name, 1),
        (_, None) => texts.mcp_new_why.to_owned(),
    };
    let back = |app: &mut App| app.set_up.form = None;
    let button = |name, kind| Button::new(name).kind(kind);
    let cancel = button(texts.cancel, Kind::Outline).build(look, back);
    let act = button(act, Kind::Main).enabled(!form.asking).build(look, App::keep_mcp);
    Sheet {
        key: "mcp",
        title: &title,
        why: &why,
        width: 576.0,
        body: Some(body(form, app.mcp_wrong(), look)),
        buttons: vec![cancel.key("cancel"), act.key("act")],
        back,
    }
    .bare(look, layer);
}

fn small(key: &str, said: &str, look: &Look) -> El {
    text(said.to_owned()).key(key.to_owned()).font(font::SMALL).color(look.theme.t.muted_foreground).wrap()
}

fn wrong(said: &str, look: &Look) -> El {
    small("wrong", said, look).color(look.theme.t.destructive_foreground).role("alert")
}

pub fn label(name: &str, look: &Look) -> El {
    text(name.to_owned()).key("name").font(font::UI_MEDIUM).color(look.theme.t.foreground)
}

fn body(form: &Form, said: Option<Wrong>, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let edits = matches!(form.way, Way::Edit);
    let wrong_name = match said {
        Some(Wrong::Name) => Some(texts.mcp_name_wrong),
        Some(Wrong::Taken) => Some(texts.mcp_name_taken),
        _ => None,
    };
    // What the agents know the server by stays.
    let names =
        labelled(look, "mcp-name", (texts.name, ""), (&form.name, edits), wrong_name, |it| &mut it.name);
    let mut all = vec![names];
    if matches!(form.way, Way::New) {
        let control =
            SegmentedControl::new(&[texts.mcp_command, texts.mcp_url], Some(usize::from(form.http)))
                .key("kind")
                .label(texts.mcp_how)
                .fit()
                .look(look.theme.segmented())
                .on_pick(|app: &mut App, at, _| {
                    if let Some(form) = &mut app.set_up.form {
                        form.http = at == 1;
                    }
                })
                .build(&look.theme.kit);
        all.push(row().key("ways").w_full().child(control));
    }
    if form.http {
        let wrong = match said {
            Some(Wrong::NoAddress) => Some(texts.mcp_url_missing),
            Some(Wrong::Address) => Some(texts.mcp_url_wrong),
            _ => None,
        };
        all.push(labelled(look, "mcp-url", (texts.mcp_url, "https://"), (&form.url, false), wrong, |it| {
            &mut it.url
        }));
    } else {
        let wrong = (said == Some(Wrong::Command)).then_some(texts.mcp_command_missing);
        let command = (texts.mcp_command, "npx");
        all.push(labelled(look, "mcp-command", command, (&form.command, false), wrong, |it| &mut it.command));
        let args_input = TextArea::new(&form.args)
            .plain()
            .label(texts.mcp_arguments)
            .auto_grow(3, 10)
            .width(None)
            .on_edit(|app: &mut App| app.mcp_field(|it| &mut it.args))
            .build(&look.theme.kit)
            .key("mcp-args");
        let args = col().key("args").w_full().gap(6.0).child(label(texts.mcp_arguments, look));
        all.push(args.child(framed(args_input, 66.0, look)));
    }
    all.push(values(form, said, look));
    if form.http {
        all.push(client(&form.client, said, look));
    }
    if let Way::Import(dropped) = &form.way
        && !dropped.is_empty()
    {
        all.push(small("dropped", &texts.mcp_dropped.replacen("{}", &dropped.join(", "), 1), look));
    }
    all.extend(form.failed.as_ref().map(|it| {
        let said = text(reason::said(it, texts)).key("failed").font(font::UI);
        said.color(t.destructive_foreground).wrap().role("alert")
    }));
    col().gap(16.0).children(all)
}

/// A field below its name, with what is wrong about it.
fn labelled(
    look: &Look,
    key: &'static str,
    (name, hint): (&str, &str),
    (edit, held): (&TextEdit, bool),
    said: Option<&str>,
    of: fn(&mut Form) -> &mut TextEdit,
) -> El {
    let input = input(edit, (name, hint), said.is_some())
        .on_edit(move |app: &mut App| app.mcp_field(of))
        .on_submit(|app: &mut App, _| app.keep_mcp());
    let input = drawn(input, key, said.is_some(), look).h(32.0);
    let input = if held { input.opacity(0.6).inert() } else { input };
    let said = said.map(|it| wrong(it, look));
    col().key(format!("{key}-field")).w_full().gap(6.0).child(label(name, look)).child(input).children(said)
}

fn input(edit: &TextEdit, (name, hint): (&str, &str), wrong: bool) -> TextInput {
    TextInput::new(edit).label(name).placeholder(hint).invalid(wrong).width(None)
}

pub fn drawn(input: TextInput, key: impl Into<String>, wrong: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let mut kit = look.theme.kit.clone();
    kit.c.text_faint = t.placeholder;
    let input = input.build(&kit).key(key.into()).w_full().fill(ground(look));
    if wrong { input } else { input.border(1.0, t.input) }
}

/// The variables of a program or the headers for an address, each with whether it is told again.
fn values(form: &Form, said: Option<Wrong>, look: &Look) -> El {
    let texts = look.texts;
    let (title, add) = if form.http {
        (texts.mcp_headers, texts.mcp_add_header)
    } else {
        (texts.mcp_variables, texts.add_variable)
    };
    let add = Button::new(add)
        .kind(Kind::Outline)
        .size(Size::Sm)
        .glyph(&icons::PLUS)
        .build(look, |app: &mut App, tx: &mut Tx| {
            if let Some(form) = &mut app.set_up.form {
                form.rows.push(Row { secret: true, ..Row::default() });
                tx.focus_when_shown(format!("mcp-name-{}", form.rows.len() - 1), false);
            }
        })
        .key("more");
    let head = row().key("head").w_full().gap(8.0).center_y().child(label(title, look)).child(spacer());
    let rows = form.rows.iter().enumerate().map(|(at, it)| value(form.http, at, it, said, look));
    col().key("values").w_full().gap(8.0).child(head.child(add)).children(rows).child(small(
        "hint",
        texts.mcp_values_hint,
        look,
    ))
}

fn value(http: bool, at: usize, known: &Row, said: Option<Wrong>, look: &Look) -> El {
    let texts = look.texts;
    let said = match said {
        Some(Wrong::RowName(it)) if it == at => Some((texts.mcp_row_name, false)),
        Some(Wrong::RowTwice(it)) if it == at => Some((texts.mcp_row_twice, false)),
        Some(Wrong::RowValue(it)) if it == at => Some((texts.mcp_row_value, true)),
        _ => None,
    };
    let number = at + 1;
    let field = |of_value: bool, edit: &TextEdit, (name, hint): (&str, &str)| {
        let key = format!("mcp-{}-{at}", if of_value { "value" } else { "name" });
        let wrong = said.is_some_and(|it| it.1 == of_value);
        let input = input(edit, (&format!("{name} {number}"), hint), wrong)
            .on_edit(move |app: &mut App| app.mcp_row(at, of_value))
            .on_submit(|app: &mut App, _| app.keep_mcp());
        let input = if of_value && known.secret { input.secure() } else { input };
        drawn(input, key, wrong, look).h(28.0)
    };
    let (named, hint) =
        if http { (texts.mcp_header_name, "Authorization") } else { (texts.mcp_variable_name, "API_KEY") };
    let name = row().key("named").w(176.0).child(field(false, &known.name, (named, hint)).w_full());
    // The daemon only knows the value of this name.
    let name = if known.kept { name.opacity(0.6).inert() } else { name };
    let hint = if known.kept { texts.mcp_kept } else { texts.mcp_value };
    let value =
        row().key("field").w_full().child(field(true, &known.value, (texts.mcp_value, hint)).w_full());
    let value = row().key("value").grow(1.0).w(0.0).child(value);
    let secret = Checkbox::new(known.secret)
        .label(texts.mcp_secret)
        .on_toggle(move |app: &mut App| {
            if let Some(row) = app.set_up.form.as_mut().and_then(|it| it.rows.get_mut(at)) {
                row.secret = !row.secret;
            }
        })
        .build(&look.theme.kit)
        .key("secret")
        .min_h(size::TARGET);
    // It can be told once its value is typed anew.
    let locked = known.kept && known.value.text.is_empty();
    let secret = if locked { row().key("locked").opacity(0.6).inert().child(secret) } else { secret };
    let name_of = known.name.text.trim();
    let of = if name_of.is_empty() { number.to_string() } else { name_of.to_owned() };
    let remove = Button::sign(&icons::X, texts.remove)
        .said(&format!("{}: {of}", texts.remove))
        .kind(Kind::GhostDestructive)
        .size(Size::Sm)
        .build(look, move |app: &mut App| {
            if let Some(form) = app.set_up.form.as_mut().filter(|it| at < it.rows.len()) {
                form.rows.remove(at);
            }
        })
        .key("remove");
    let line = row().key("line").w_full().gap(8.0).center_y();
    let line = line.child(name).child(value).child(secret).child(remove);
    col().key(format!("value-{at}")).w_full().gap(4.0).child(line).children(said.map(|it| wrong(it.0, look)))
}

/// Who Crucible is to the server that signs the user in.
fn client(known: &Client, said: Option<Wrong>, look: &Look) -> El {
    let texts = look.texts;
    let choice = SegmentedControl::new(&[texts.mcp_client_auto, texts.manual], Some(usize::from(known.own)))
        .key("choice")
        .label(texts.mcp_client)
        .fit()
        .look(look.theme.segmented())
        .on_pick(|app: &mut App, at, _| {
            if let Some(form) = &mut app.set_up.form {
                form.client.own = at == 1;
            }
        })
        .build(&look.theme.kit);
    let head = row().key("head").w_full().flex_wrap().gap(8.0).center_y();
    let head = head.child(label(texts.mcp_client, look)).child(spacer()).child(choice);
    let why = if known.own { texts.mcp_client_own_why } else { texts.mcp_client_auto_why };
    let all = col().key("client").w_full().gap(12.0).child(head).child(small("why", why, look));
    if !known.own {
        return all;
    }
    let wrong = |of: Wrong, words: &'static str| (said == Some(of)).then_some(words);
    let secret = if known.kept { texts.mcp_kept } else { texts.mcp_client_secret_hint };
    let input = input(&known.secret, (texts.mcp_client_secret, secret), false)
        .secure()
        .on_edit(|app: &mut App| app.mcp_field(|it| &mut it.client.secret))
        .on_submit(|app: &mut App, _| app.keep_mcp());
    let secret = col().key("mcp-client-secret-field").w_full().gap(6.0);
    let secret = secret.child(label(texts.mcp_client_secret, look));
    let secret = secret.child(drawn(input, "mcp-client-secret", false, look).h(32.0));
    all.child(labelled(
        look,
        "mcp-client-id",
        (texts.mcp_client_id, ""),
        (&known.id, false),
        wrong(Wrong::Client, texts.mcp_client_missing),
        |it| &mut it.client.id,
    ))
    .child(secret)
    .child(labelled(
        look,
        "mcp-issuer",
        (texts.mcp_issuer, "https://"),
        (&known.issuer, false),
        wrong(Wrong::Issuer, texts.mcp_url_wrong),
        |it| &mut it.client.issuer,
    ))
    .child(labelled(
        look,
        "mcp-tokens",
        (texts.mcp_tokens, "https://"),
        (&known.tokens, false),
        wrong(Wrong::Tokens, texts.mcp_url_wrong),
        |it| &mut it.client.tokens,
    ))
}
