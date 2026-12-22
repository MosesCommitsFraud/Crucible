//! Where settings read secrets from instead of keeping them.

pub mod source;

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::SecretStore;
use crucible_theme::{font, icons, programs};
use rune::{El, LiveRegion, TextEdit, Tx, col, icon, row, text};
use rune_kit::TextInput;

use super::lines::{card, headed, held, line, line_drawn};
use super::scope;
use super::veil::veiled;
use crate::app::App;
use crate::confirm::Confirm;
use crate::secrets::{Form, NAME};
use crate::sheet::Sheet;

const WIDTH: f32 = 448.0;

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    let free = look;
    let look = &Look { fixed: app.scope().map(|_| texts.set_for_all), ..look.clone() };
    let add = Button::new(texts.add_provider)
        .kind(Kind::Outline)
        .size(Size::Xs)
        .glyph(&icons::PLUS)
        .sign_size(12.0)
        .enabled(app.link.is_some())
        .build(look, |app: &mut App, tx: &mut Tx| app.add_secret_store(tx))
        .key("add");
    let title = text(texts.secret_providers).key("title").font(font::SECTION).color(look.theme.t.foreground);
    let head = row().key("head").w_full().min_h(24.0).px(16.0).gap(12.0).center_y().justify_between();
    let head = head.child(title.role("heading")).child(held(look, add));
    let rows = match app.secrets.stores.as_deref() {
        None => Vec::new(),
        Some([]) => {
            vec![line(look, texts.no_secret_providers, Some(texts.no_secret_providers_detail)).key("none")]
        }
        Some(all) => all.iter().map(|it| store(app, it, look)).collect(),
    };
    dialogs(app, free, layer);
    vec![scope::sentence(app, free, layer), headed("secret-providers", head, card(look, rows))]
}

fn store(app: &App, it: &SecretStore, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let id = it.id.clone();
    let words = [texts.account_hidden, texts.show_account, texts.hide_account];
    let kind = text("1Password ·").key("kind").font(font::SMALL).color(t.muted_foreground);
    let account = veiled(look, &it.account, app.secrets.shown.contains(&id), words, move |app: &mut App| {
        if !app.secrets.shown.remove(&id) {
            app.secrets.shown.insert(id.clone());
        }
    });
    let about = row().key("about").min_h(18.0).gap(4.0).center_y().child(kind).child(account.my(-3.0));
    let act = |name: &str, key: &str, act: fn(&mut App, &str)| {
        let id = it.id.clone();
        let said = format!("{name}: {}", it.name);
        let button = Button::new(name).said(&said).kind(Kind::Ghost).size(Size::Xs);
        button.build(look, move |app: &mut App| act(app, &id)).key(key.to_owned())
    };
    let acts = row().key("acts").gap(4.0).center_y();
    let acts = acts.child(act(texts.edit, "edit", App::edit_secret_store));
    let acts = acts.child(act(texts.remove, "remove", |app, id| app.secrets.removing = Some(id.to_owned())));
    let sign = icon(&programs::ONE_PASSWORD, 18.0).color(t.foreground.alpha(t.foreground.a * 0.8));
    let named = line_drawn(look, &it.name, Some(about), None, None).key("line").w(0.0).grow(1.0);
    // The sign stands in the line of the name.
    let sign = row().key("sign").pl(16.0).pt(13.0).child(sign.a11y_hidden());
    row()
        .key(format!("store-{}", it.id))
        .w_full()
        .items_start()
        .child(sign)
        .child(named.pl(8.0).child(held(look, acts)))
}

fn dialogs(app: &App, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    if let Some(form) = &app.secrets.form {
        return form_dialog(app, form, look, layer);
    }
    let Some(id) = &app.secrets.removing else { return };
    let name = app.secrets.all().iter().find(|it| it.id == *id).map_or(id, |it| &it.name);
    let t = &look.theme.t;
    let uses = app.secret_uses(id, texts);
    let why = if uses.is_empty() { texts.secret_unused } else { texts.secret_used };
    let lines = uses.into_iter().enumerate().map(|(at, it)| {
        text(it).key(format!("use-{at}")).font(font::UI).color(t.foreground).wrap().wrap_anywhere()
    });
    Confirm {
        key: "remove-secret-store",
        title: &texts.mcp_remove.replacen("{}", name, 1),
        why: &why.replacen("{}", name, 1),
        lines: lines.collect(),
        cancel: (texts.cancel, |app: &mut App| app.secrets.removing = None),
        act: Some((texts.remove_provider, App::remove_secret_store)),
        harmless: false,
    }
    .show(look, layer);
}

fn form_dialog(app: &App, form: &Form, look: &Look, layer: &mut Vec<El>) {
    let (t, texts) = (&look.theme.t, look.texts);
    let title = match &form.before {
        Some(before) => texts.edit_named.replacen("{}", &before.name, 1),
        None => texts.add_secret_provider.to_owned(),
    };
    let field = |key: &'static str, name: &str, hint: &str, edit: &TextEdit, wrong: Option<&str>, of| {
        let of: fn(&mut Form) -> &mut TextEdit = of;
        let mut kit = look.theme.kit.clone();
        kit.c.text_faint = t.placeholder;
        let edit = TextInput::new(edit)
            .label(name)
            .placeholder(hint)
            .width(None)
            .on_edit(move |app: &mut App| of(app.secrets.form.get_or_insert_default()))
            .on_submit(|app: &mut App, _| app.keep_secret_store())
            .build(&kit)
            .key(key)
            .w_full();
        let edit = if wrong.is_some() { edit.border(1.0, t.destructive) } else { edit };
        let named = text(name.to_owned()).font(font::UI_MEDIUM).color(t.foreground);
        let wrong = wrong.map(|it| {
            let said = text(it.to_owned()).key("wrong").font(font::SMALL).color(look.theme.error).wrap();
            said.role("alert").live_region(LiveRegion::Assertive)
        });
        col().key(format!("{key}-field")).w_full().gap(6.0).child(named).child(edit).children(wrong)
    };
    let [wrong_name, wrong_account] = app.secrets.problems(form, texts);
    let name = field(NAME, texts.name, texts.secret_name_hint, &form.name, wrong_name, |it| &mut it.name);
    let account = field(
        "secret-store-account",
        texts.account,
        "my.1password.com",
        &form.account,
        wrong_account,
        |it| &mut it.account,
    );
    let note = text(texts.op_account_detail).key("note").font(font::SMALL).color(t.muted_foreground).wrap();
    let act = if form.before.is_some() { texts.save_changes } else { texts.add_provider };
    let fine = wrong_name.is_none() && wrong_account.is_none();
    let back = |app: &mut App| app.secrets.form = None;
    let cancel = Button::new(texts.cancel).kind(Kind::Outline).build(look, back).key("cancel");
    let act = Button::new(act).kind(Kind::Main).enabled(fine).build(look, App::keep_secret_store).key("act");
    Sheet {
        key: "secret-store",
        title: &title,
        why: &texts.secret_provider_detail.replacen("{}", &app.name_of(&None), 1),
        width: WIDTH,
        body: Some(col().w_full().gap(16.0).child(name).child(account.child(note))),
        buttons: vec![cancel, act],
        back,
    }
    .closable(look, layer);
}
