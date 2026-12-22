//! What keeps issues beside the servers of repositories, and the fields for tokens.

use crucible_kit::{Button, Kind, Look, Size, ground, skeleton};
use crucible_proto::{Command, IssueSource, Project, Service, SignedIn};
use crucible_theme::{font, icons, marks};
use rune::{El, Tx, col, row, text};
use rune_kit::TextInput;

use super::super::lines::{List, card, headed, held};
use super::super::secrets::source;
use super::{Row, coded, faint, head, linked, mark, plain, quiet};
use crate::app::App;
use crate::services::{BITBUCKET_API, Form, Slot, Wrong, name};

/// How wide the fields are.
const FIELD: f32 = 224.0;
const WIDE_FIELD: f32 = 320.0;
const TRACKERS: [Service; 2] = [Service::Linear, Service::Jira];

pub fn group(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let rows = match &app.services.list {
        None => {
            let waiting = col().key("waiting").w_full().px(16.0).py(12.0).gap(12.0);
            vec![waiting.child(skeleton(look, 16.0).w(160.0)).child(skeleton(look, 32.0).w_full())]
        }
        Some(_) => TRACKERS.into_iter().flat_map(|it| accounts(app, it, look, layer)).collect(),
    };
    headed("trackers", head(look, look.texts.issue_trackers, None), card(look, rows))
}

/// The first account has a line even while there is none, so that it can be added there.
fn accounts(app: &App, service: Service, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let mut all = vec![app.services.signed(service).find(|it| it.id.is_empty())];
    all.extend(app.services.signed(service).filter(|it| !it.id.is_empty()).map(Some));
    all.into_iter().map(|it| one(app, service, it, look, layer)).collect()
}

fn one(app: &App, service: Service, signed: Option<&SignedIn>, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let slot = Slot::new(service, signed.map_or("", |it| &it.id));
    let sign = if service == Service::Linear { &marks::LINEAR } else { &marks::JIRA };
    let linear = service == Service::Linear;
    let said = match signed {
        None if linear => texts.linear_unconnected.to_owned(),
        None => texts.jira_unconnected.to_owned(),
        Some(it) => {
            let who = [&it.name, &it.site].into_iter().find(|it| !it.is_empty());
            let who = texts.connected_as.replace("{}", who.map_or(name(service), |it| it));
            let linked = app.state.projects.values().filter(|it| takes_from(it, &slot)).count();
            let more = match linked {
                0 if linear => texts.linear_unlinked.to_owned(),
                0 => texts.jira_unlinked.to_owned(),
                _ => (texts.projects_linked)(linked),
            };
            format!("{who} · {more}")
        }
    };
    let site = signed.map(|it| it.site.clone()).filter(|it| !it.is_empty());
    let site =
        site.map(|it| text(it).key("site").font(font::SMALL).color(t.muted_foreground).truncate().shrink());
    let key = slot.form.clone();
    let line = Row {
        key: &key,
        name: name(service),
        mark: mark(look, plain(look, sign), if signed.is_some() { t.success } else { quiet(look) }),
        beside: site.into_iter().collect(),
        said: coded(look, &said, faint(look)).key("said"),
        end: None,
        more: Some(Box::new(|| {
            let mut rows = fields(app, &slot, signed, look, layer);
            if signed.is_some() {
                rows.extend(projects(app, &slot, look, layer));
            }
            // Another account is added from the line of the first.
            if slot.id.is_empty() && app.services.signed(service).next().is_some() {
                rows.extend(another(app, service, look, layer));
            }
            col().w_full().children(rows)
        })),
    };
    line.build(app, look)
}

fn takes_from(project: &Project, slot: &Slot) -> bool {
    project.issues.as_ref().is_some_and(|it| it.service == slot.service && it.account == slot.id)
}

/// A name, what it means and something to set it with.
fn part(key: &str, look: &Look, name: &str, about: Vec<El>, control: Option<El>) -> El {
    let named = text(name.to_owned()).key("name").font(font::UI_MEDIUM).color(look.theme.t.foreground).wrap();
    let about = col().key("about").w(0.0).grow(1.0).gap(4.0).child(named).children(about);
    let part = row().key(key.to_owned()).w_full().px(16.0).py(12.0).gap(12.0).center_y().child(about);
    part.children(control.map(|it| held(look, it)))
}

/// Why the token of a form was not taken.
pub(super) fn wrong(app: &App, form: &str, look: &Look) -> Option<El> {
    let wrong = app.services.wrong.as_ref().filter(|it| it.0 == form).map(|it| &it.1);
    let said = match wrong {
        _ if app.services.form(form).from.misplaced() => look.texts.bad_secret_reference.to_owned(),
        None => return None,
        Some(wrong) => said(wrong, look),
    };
    let ink = look.theme.t.destructive;
    Some(text(said).key("wrong").font(super::DETAIL).color(ink).wrap().role("alert"))
}

fn said(wrong: &Wrong, look: &Look) -> String {
    match wrong {
        Wrong::Missing(what) => look.texts.enter_first.replace("{}", what(look.texts)),
        Wrong::Refused(failure) => crate::reason::said(failure, look.texts),
    }
}

/// A field of a form. `of` says which.
pub(super) fn field(
    app: &App,
    slot: &Slot,
    look: &Look,
    (key, label, hint, wide): (&str, &str, &str, Option<f32>),
    of: fn(&mut Form) -> &mut rune::TextEdit,
) -> TextInputIn {
    let written = of(&mut app.services.form(&slot.form)).clone();
    let form = slot.form.clone();
    let input = TextInput::new(&written)
        .label(label)
        .placeholder(hint)
        .width(wide)
        .on_edit(move |app: &mut App| of(app.services.form_mut(&form)));
    TextInputIn {
        input,
        key: key.to_owned(),
        wide,
        busy: app.services.is_busy(),
        fill: ground(look),
        edge: look.theme.t.input,
    }
}

/// A field with the measures of this page.
pub(super) struct TextInputIn {
    input: TextInput,
    key: String,
    wide: Option<f32>,
    busy: bool,
    fill: rune::Color,
    edge: rune::Color,
}

impl TextInputIn {
    pub(super) fn with(mut self, change: impl FnOnce(TextInput) -> TextInput) -> Self {
        self.input = change(self.input);
        self
    }

    pub(super) fn build(self, look: &Look) -> El {
        let field =
            self.input.build(&look.theme.kit).key(self.key).h(28.0).fill(self.fill).border(1.0, self.edge);
        let field = match self.wide {
            Some(wide) => field.w(wide),
            None => field.w_full(),
        };
        // It may not be changed while it is on its way.
        if self.busy { field.inert() } else { field }
    }
}

/// The field for a token, or for where it lies in a password manager, with the choice between the two before it.
pub(super) fn token(
    app: &App,
    slot: &Slot,
    look: &Look,
    (label, hint, wide): (&str, &str, Option<f32>),
    layer: &mut Vec<El>,
) -> (Option<El>, TextInputIn) {
    let from = app.services.form(&slot.form).from;
    let store = from.store.as_deref();
    let picked = source::offered(app, store).then(|| {
        let form = slot.form.clone();
        let choose = move |app: &mut App, store: Option<String>, _: &mut Tx| {
            app.services.form_mut(&form).from.store = store;
        };
        source::pick(app, look, format!("token-source-{}", slot.form), label, store, choose, layer)
    });
    let sent = slot.clone();
    let field = if store.is_some() {
        let label = look.texts.secret_reference_of.replacen("{}", label, 1);
        let place = ("token-place", label.as_str(), "op://vault/item/field", wide);
        field(app, slot, look, place, |it| &mut it.from.place)
    } else {
        field(app, slot, look, ("token", label, hint, wide), |it| &mut it.token).with(TextInput::secure)
    };
    (picked, field.with(|it| it.on_submit(move |app: &mut App, _| app.sign_in_to(&sent))))
}

/// The same, sent once it is left.
fn secret(
    app: &App,
    slot: &Slot,
    kept: bool,
    look: &Look,
    (label, wide): (&str, f32),
    layer: &mut Vec<El>,
) -> El {
    let hint = if kept { look.texts.secret_kept } else { look.texts.not_set };
    let left = slot.clone();
    let (picked, field) = token(app, slot, look, (label, hint, Some(wide)), layer);
    let field = row().key("secret").child(field.build(look)).on_focus_within_change(
        move |app: &mut App, within, _: &mut Tx| {
            if !within {
                app.leave_token(&left);
            }
        },
    );
    row().gap(6.0).center_y().children(picked).child(field)
}

fn fields(app: &App, slot: &Slot, signed: Option<&SignedIn>, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let (token, page) = match slot.service {
        Service::Linear => (texts.personal_api_key, "https://linear.app/settings/account/security"),
        _ => (texts.api_token, "https://id.atlassian.com/manage-profile/security/api-tokens"),
    };
    let mut rows = beside(app, slot, look);
    let mut about = vec![
        linked(look, texts.stored_on_server, t.muted_foreground, texts.create_one, page.into()).key("detail"),
    ];
    about.extend(wrong(app, &slot.form, look));
    let wide = if signed.is_some() { FIELD - 36.0 } else { FIELD };
    let away = signed.map(|_| {
        let gone = slot.clone();
        Button::sign(&icons::X, &texts.disconnect.replace("{}", name(slot.service)))
            .kind(Kind::GhostDestructive)
            .size(Size::Sm)
            .sign_size(14.0)
            .enabled(!app.services.is_busy())
            .build(look, move |app: &mut App, _: &mut Tx| app.sign_out_of(&gone))
            .key("disconnect")
    });
    let field = secret(app, slot, signed.is_some(), look, (token, wide), layer);
    let control = row().gap(8.0).center_y().child(field).children(away);
    rows.push(part("token", look, token, about, Some(control)));
    rows
}

/// What a service needs beside the token.
fn beside(app: &App, slot: &Slot, look: &Look) -> Vec<El> {
    let texts = look.texts;
    if slot.service != Service::Jira {
        return Vec::new();
    }
    let site = ("field", texts.jira_site, "yourteam.atlassian.net", Some(FIELD));
    let user = ("field", texts.account_email, "you@example.com", Some(FIELD));
    vec![
        part(
            "site",
            look,
            texts.jira_site,
            vec![],
            Some(field(app, slot, look, site, |it| &mut it.site).build(look)),
        ),
        part(
            "user",
            look,
            texts.account_email,
            vec![],
            Some(field(app, slot, look, user, |it| &mut it.user).build(look)),
        ),
    ]
}

/// Which team or project each project takes its issues from.
fn projects(app: &App, slot: &Slot, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let places = app.services.places.iter();
    let places: Vec<_> =
        places.filter(|it| it.source.service == slot.service && it.source.account == slot.id).collect();
    let projects = crate::overview::projects(app);
    if projects.is_empty() || places.is_empty() && !projects.iter().any(|it| takes_from(it, slot)) {
        return Vec::new();
    }
    let what = if slot.service == Service::Linear { texts.linear_projects } else { texts.jira_projects };
    let mut rows = vec![part(
        "projects",
        look,
        texts.projects,
        vec![coded(look, what, t.muted_foreground).key("detail")],
        None,
    )];
    for project in projects {
        let own = project.issues.as_ref().filter(|_| takes_from(project, slot));
        let mut choices: Vec<(Option<IssueSource>, String)> = vec![(None, texts.not_bound.to_owned())];
        choices.extend(
            places.iter().map(|it| (Some(it.source.clone()), format!("{} ({})", it.name, it.source.place))),
        );
        // The service may not say so any more, or not yet.
        if let Some(own) = own.filter(|own| places.iter().all(|it| it.source != **own)) {
            choices.push((Some(own.clone()), own.place.clone()));
        }
        let (sources, names): (Vec<_>, Vec<_>) = choices.into_iter().unzip();
        let chosen = sources.iter().position(|it| it.as_ref() == own);
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let (id, key) = (project.id, format!("issues-{}-{}", slot.form, project.id));
        let list = List {
            key: key.clone().into(),
            name: &project.name,
            choices: &names,
            chosen,
            wide: FIELD,
            picture: None,
        };
        let field = list.build(app, look, layer, move |app: &mut App, at, _: &mut Tx| {
            if let Some(from) = sources.get(at) {
                app.run(Command::TakeIssues { project: id, from: from.clone() });
            }
        });
        rows.push(part(&key, look, &project.name, vec![], Some(field)));
    }
    rows
}

/// A token for one more account, kept beside the first.
fn another(app: &App, service: Service, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let slot = app.services.next(service);
    let form: &'static str = if service == Service::Linear { "linear-new" } else { "jira-new" };
    let about =
        |said: &str| coded(look, &said.replace("{}", name(service)), t.muted_foreground).key("detail");
    if !app.services.adding.contains(form) {
        let add = Button::new(texts.add_account_new)
            .kind(Kind::Outline)
            .size(Size::Xs)
            .glyph(&icons::PLUS)
            .build(look, move |app: &mut App, _: &mut Tx| {
                app.services.adding.insert(form);
            })
            .key("add");
        return vec![part(
            "another",
            look,
            texts.another_account,
            vec![about(texts.another_account_detail)],
            Some(add),
        )];
    }
    let label = if service == Service::Linear { texts.personal_api_key } else { texts.api_token };
    let mut said = vec![about(texts.for_new_account)];
    said.extend(wrong(app, form, look));
    let mut rows: Vec<_> = beside(app, &slot, look);
    rows.push(part("token", look, label, said, Some(secret(app, &slot, false, look, (label, FIELD), layer))));
    vec![col().key("another").w_full().children(rows)]
}

/// Bitbucket has no program of its own, so its tokens are written here.
pub(super) fn bitbucket(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let signed = app.services.signed(Service::Bitbucket).next().is_some();
    let scoped = Slot::new(Service::Bitbucket, "");
    let own = Slot { form: BITBUCKET_API.into(), ..scoped.clone() };
    let about = |said: &str, slot: &Slot| {
        let mut about = vec![coded(look, said, t.muted_foreground).key("detail")];
        about.extend(wrong(app, &slot.form, look));
        about
    };
    let user = ("field", texts.atlassian_email, "you@example.com", Some(FIELD));
    let user = field(app, &own, look, user, |it| &mut it.user).build(look);
    let access = secret(app, &scoped, signed, look, (texts.access_token, WIDE_FIELD), layer);
    let api = secret(app, &own, signed, look, (texts.api_token, WIDE_FIELD), layer);
    let email = vec![coded(look, texts.atlassian_email_detail, t.muted_foreground).key("detail")];
    let away = signed.then(|| {
        let gone = scoped.clone();
        let remove = Button::new(texts.remove).kind(Kind::Outline).size(Size::Xs);
        let remove = remove.enabled(!app.services.is_busy());
        let remove =
            remove.build(look, move |app: &mut App, _: &mut Tx| app.sign_out_of(&gone)).key("remove");
        row().w_full().pt(8.0).justify_end().child(held(look, remove))
    });
    col()
        .w_full()
        .child(part(
            "access",
            look,
            texts.access_token,
            about(texts.access_token_detail, &scoped),
            Some(access),
        ))
        .child(part("user", look, texts.atlassian_email, email, Some(user)))
        .child(part("api", look, texts.api_token, about(texts.bitbucket_api_token_detail, &own), Some(api)))
        .children(away)
}
