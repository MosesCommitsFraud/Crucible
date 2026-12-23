//! What is set for GitHub: a token for each of its servers, and which sign-in of `gh` is used there.

pub mod overrides;

use crucible_kit::{Button, Kind, Look, Size, ground};
use crucible_proto::{HostAccount, HostSeen};
use crucible_theme::{font, icons, size};
use rune::{El, Tx, col, row, text};
use rune_kit::{ControlSize, Switch, TextInput};

use super::super::lines::{List, held};
use super::super::secrets::source;
use super::{DETAIL, account, coded, linked};
use crate::app::App;
use crate::rules::Logins;
use crate::services::{Form, GITHUB};

/// How wide the field for the name of a server is.
const HOST: f32 = 192.0;

pub fn details(app: &App, seen: &HostSeen, look: &Look, layer: &mut Vec<El>) -> El {
    let accounts = seen.there().then(|| accounts(app, seen, look, layer));
    col().w_full().gap(24.0).child(token_form(app, look, layer)).children(accounts)
}

/// A token goes before everything else, so that nobody has to sign in to `gh`.
fn token_form(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (form, busy) = (app.services.form(), app.services.busy);
    let host = form.host.text.trim().to_lowercase();
    let saved: Vec<_> = app.services.signed().map(|it| it.host.as_str()).collect();
    let kept = saved.contains(&host.as_str());
    let page = if host.is_empty() { GITHUB } else { &host };
    let page = format!("https://{page}/settings/personal-access-tokens/new");
    let about = linked(look, texts.github_token_detail, t.muted_foreground, texts.create_token, page);
    let label =
        |said: &str| text(said.to_owned()).font(font::UI_MEDIUM.lh(16.0)).color(t.foreground).a11y_hidden();
    let place = TextInput::new(&form.host)
        .label(texts.host_name)
        .placeholder(GITHUB)
        .width(Some(HOST))
        .on_edit(|app: &mut App| &mut app.services.form_mut().host);
    let place = field(look, place, busy).key("host").w(HOST);
    let (picked, secret) = token(app, &form, kept, look, layer);
    let secret = col().w(0.0).grow(1.0).child(secret);
    let secret = row().w_full().gap(6.0).center_y().children(picked).child(secret);
    let fields = row()
        .key("fields")
        .w_full()
        .gap(12.0)
        .child(col().gap(6.0).child(label(texts.host_name)).child(place))
        .child(col().w(0.0).grow(1.0).gap(6.0).child(label(texts.token)).child(secret));
    let said = match saved.is_empty() {
        true => texts.no_token_saved.to_owned(),
        false => texts.token_saved_for.replace("{}", &saved.join(", ")),
    };
    let said = text(said).key("saved").font(font::SMALL).color(t.muted_foreground).wrap().grow(1.0).shrink();
    let ready = !host.is_empty() && form.from.is_ready(&form.token) && !busy;
    let remove = kept.then(|| {
        let remove = Button::new(texts.remove).kind(Kind::Outline).size(Size::Xs).enabled(!busy);
        remove.build(look, move |app: &mut App, _: &mut Tx| app.sign_out_of(host.clone())).key("remove")
    });
    let save = Button::new(texts.save)
        .kind(Kind::Main)
        .size(Size::Xs)
        .enabled(ready)
        .build(look, |app: &mut App, _: &mut Tx| app.sign_in_to_host())
        .key("save");
    let buttons = row().gap(8.0).children(remove).child(save);
    let end = row().key("end").w_full().gap(12.0).center_y().child(said).child(held(look, buttons));
    col()
        .key("token-form")
        .w_full()
        .gap(12.0)
        .child(row().w_full().max_w(672.0).child(about.key("about")))
        .child(held_wide(look, fields))
        .children(wrong(app, &form, look))
        .child(end)
}

/// Why the token was not taken.
fn wrong(app: &App, form: &Form, look: &Look) -> Option<El> {
    let said = match &app.services.wrong {
        _ if form.from.misplaced() => look.texts.bad_secret_reference.to_owned(),
        wrong => crate::reason::said(wrong.as_ref()?, look.texts),
    };
    let ink = look.theme.t.destructive;
    Some(text(said).key("wrong").font(DETAIL).color(ink).wrap().role("alert"))
}

/// A field with the measures of this page. It may not be changed while it is on its way.
fn field(look: &Look, input: TextInput, busy: bool) -> El {
    let field = input.build(&look.theme.kit).h(28.0).fill(ground(look)).border(1.0, look.theme.t.input);
    if busy { field.inert() } else { field }
}

/// The field for the token, or for where it lies in a password manager, with the choice between the two before it.
fn token(app: &App, form: &Form, kept: bool, look: &Look, layer: &mut Vec<El>) -> (Option<El>, El) {
    let (texts, store) = (look.texts, form.from.store.as_deref());
    let picked = source::offered(app, store).then(|| {
        let choose =
            |app: &mut App, store: Option<String>, _: &mut Tx| app.services.form_mut().from.store = store;
        source::pick(app, look, "token-source".to_owned(), texts.token, store, choose, layer)
    });
    let (input, key) = if store.is_some() {
        let input = TextInput::new(&form.from.place)
            .label(texts.secret_reference_of.replacen("{}", texts.token, 1))
            .placeholder("op://vault/item/field")
            .on_edit(|app: &mut App| &mut app.services.form_mut().from.place);
        (input, "token-place")
    } else {
        let input = TextInput::new(&form.token)
            .label(texts.token)
            .placeholder(if kept { texts.secret_kept } else { texts.not_set })
            .secure()
            .on_edit(|app: &mut App| &mut app.services.form_mut().token);
        (input, "token")
    };
    let input = input.width(None).on_submit(|app: &mut App, _| app.sign_in_to_host());
    (picked, field(look, input, app.services.busy).key(key).w_full())
}

fn held_wide(look: &Look, fields: El) -> El {
    if look.fixed.is_some() { fields.opacity(0.5).inert() } else { fields }
}

fn accounts(app: &App, seen: &HostSeen, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts, shown) = (&look.theme.t, look.texts, app.forges.shown);
    let list = col().key("accounts").w_full().gap(16.0);
    if seen.accounts.is_empty() {
        return list.child(coded(look, texts.choose_accounts_later, t.muted_foreground).key("later"));
    }
    let (sign, said) =
        if shown { (&icons::EYE_OFF, texts.hide_accounts) } else { (&icons::EYE, texts.show_accounts) };
    let eye = Button::sign(sign, said)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .build(look, |app: &mut App, _: &mut Tx| app.forges.shown = !app.forges.shown)
        .key("eye");
    let about = coded(look, texts.choose_accounts, t.muted_foreground).grow(1.0).shrink();
    let head = row().key("head").w_full().gap(12.0).center_y().child(about).child(eye);
    let mut hosts: Vec<&str> = Vec::new();
    // Rules of a server that nobody is signed in to any more can still be taken away.
    let ruled =
        app.state.repos.hosts.iter().filter(|(_, it)| !(it.owners.is_empty() && it.repositories.is_empty()));
    for host in seen.accounts.iter().map(|it| &it.host).chain(ruled.map(|it| it.0)) {
        if !hosts.contains(&host.as_str()) {
            hosts.push(host);
        }
    }
    let hosts: Vec<_> = hosts.into_iter().map(|it| one(app, it, &seen.accounts, look, layer)).collect();
    list.child(head).children(hosts)
}

/// What can be chosen for one server.
fn one(app: &App, host: &str, all: &[HostAccount], look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts, shown) = (&look.theme.t, look.texts, app.forges.shown);
    let warned = |said: String| text(said).font(font::SMALL).color(t.warning).wrap().grow(1.0).shrink();
    let choice = app.state.repos.hosts.get(host).cloned().unwrap_or_default();
    let here = || all.iter().filter(|it| it.host == host);
    let own: Vec<_> = here().filter(|it| it.variable.is_empty()).collect();
    let logins = Logins::of(host, all, Some(&choice));
    let (names, active) = (&logins.usable, logins.active);
    let gone = choice.account.as_ref().is_some_and(|it| !names.contains(&it.as_str()));

    let title = text(host.to_owned()).key("name").font(font::SMALL_MEDIUM).color(t.foreground);
    let alone = (names.len() == 1).then(|| {
        let words = text(texts.signed_in_as).font(font::SMALL).color(t.muted_foreground);
        row().key("who").gap(4.0).center_y().child(words).child(account(look, names[0], shown).my(-4.0))
    });
    let (whose, on) = (host.to_owned(), !choice.off);
    let switch = Switch::new(on)
        .key("choice")
        .label(texts.use_host.replace("{}", host))
        .hide_label()
        .control_size(ControlSize::Regular)
        .on_toggle_tx(move |app: &mut App, _: &mut Tx| app.change_host(&whose, |it| it.off = on))
        .build(&look.theme.kit)
        .min_h(size::TARGET)
        .center_y();
    let named = col().w(0.0).grow(1.0).gap(2.0).child(title).children(alone);
    let line = row().key("line").w_full().gap(12.0).center_y().child(named).child(held(look, switch));

    let several = (names.len() > 1).then(|| {
        // Names are only written where they may be read.
        let active = match active.filter(|_| shown) {
            Some(it) => format!("{} ({it})", texts.active_gh_account),
            None => texts.active_gh_account.to_owned(),
        };
        let numbered = |at: usize| format!("{} {}", texts.account, at + 1);
        let mut choices = vec![active];
        choices.extend(
            names.iter().enumerate().map(|(at, it)| if shown { (*it).to_owned() } else { numbered(at) }),
        );
        let choices: Vec<&str> = choices.iter().map(String::as_str).collect();
        let chosen = choice.account.as_ref().and_then(|it| names.iter().position(|name| name == it));
        let (key, label) = (format!("account-{host}"), texts.host_account.replace("{}", host));
        let list = List {
            key: key.into(),
            name: &label,
            choices: &choices,
            chosen: Some(chosen.map_or(0, |it| it + 1)),
            wide: 256.0,
            picture: None,
        };
        let (whose, names) = (host.to_owned(), names.iter().map(|it| (*it).to_owned()).collect::<Vec<_>>());
        let field = list.build(app, look, layer, move |app: &mut App, at, _: &mut Tx| {
            let who = at.checked_sub(1).and_then(|it| names.get(it).cloned());
            app.change_host(&whose, |it| it.account = who);
        });
        let field = if choice.off { field.opacity(0.64).inert() } else { field };
        let words = text(texts.default_account).font(font::SMALL).color(t.muted_foreground);
        row()
            .key("whose")
            .w_full()
            .gap(12.0)
            .center_y()
            .justify_between()
            .child(words)
            .child(held(look, field))
    });

    let gone = gone.then(|| {
        let whose = host.to_owned();
        let back = Button::new(texts.use_active_login).kind(Kind::Outline).size(Size::Xs);
        let back = back.build(look, move |app: &mut App| app.change_host(&whose, |it| it.account = None));
        let said = warned(texts.account_gone.to_owned());
        row().key("gone").w_full().gap(12.0).center_y().child(said).child(held(look, back.key("active")))
    });
    let broken = own.iter().filter(|it| !it.works).map(|it| {
        let why = if it.said.is_empty() { texts.account_invalid } else { &it.said };
        let ink = t.muted_foreground.alpha(t.muted_foreground.a * 0.7);
        let said = text(texts.account_broken.replace("{}", why)).font(font::SMALL).color(ink).wrap().shrink();
        let who = account(look, &it.name, shown).my(-4.0);
        row().key(format!("broken-{}", it.name)).w_full().gap(4.0).center_y().child(who).child(said)
    });
    let overrides = overrides::section(app, host, &logins, look, layer);
    let forced = here().find(|it| !it.variable.is_empty()).map(|it| {
        row().key("forced").w_full().child(warned(texts.account_forced.replace("{}", &it.variable)))
    });
    col()
        .key(format!("on-{host}"))
        .w_full()
        .gap(8.0)
        .child(line)
        .children(several)
        .children(gone)
        .children(broken)
        .children(overrides)
        .children(forced)
}
