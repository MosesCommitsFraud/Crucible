//! The servers that say what is left of quotas, and the window in which one is added.

use crucible_kit::{Button, Kind, Look, Size, ground};
use crucible_proto::{Call, Failure, QuotaSource, SecretReference};
use crucible_theme::{font, icons};
use rune::{El, TextEdit, Tx, col, row, text};
use rune_kit::TextInput;

use crate::app::App;
use crate::confirm::Confirm;
use crate::reason;
use crate::secrets::Source;
use crate::settings::lines::{card, headed, held, line};
use crate::settings::secrets::source;
use crate::sheet::Sheet;
use crate::usage::quota_name;

/// One that is being added.
#[derive(Default)]
pub struct Adding {
    url: TextEdit,
    token: TextEdit,
    from: Source,
    label: TextEdit,
    busy: bool,
    wrong: Option<(Written, Failure)>,
}

/// The name, the address and the token, and where that is read from instead.
type Written = ([String; 3], Option<SecretReference>);

#[derive(Default)]
pub struct Asked {
    pub adding: Option<Adding>,
    /// The id of the one that is to go.
    removing: Option<String>,
}

pub fn group(app: &App, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let title = text(texts.usage_providers).key("title").font(font::SECTION).color(t.foreground);
    let add = Button::new(texts.add_quota)
        .kind(Kind::Outline)
        .size(Size::Xs)
        .glyph(&icons::PLUS)
        .enabled(app.link.is_some())
        .build(look, |app: &mut App, tx: &mut Tx| {
            app.agents.quotas.adding = Some(Adding::default());
            tx.focus_when_shown("quota-url", false);
        })
        .key("add-quota");
    let head = row()
        .key("head")
        .w_full()
        .min_h(28.0)
        .px(16.0)
        .center_y()
        .justify_between()
        .child(title)
        .child(held(look, add));
    let rows = app.spending.here.quotas.iter().map(|it| {
        let name = quota_name(it);
        // A line without a name of its own is called after its address.
        let (name, more) = match it.label.is_empty() {
            true => (it.url.as_str(), texts.quota_kind.to_owned()),
            false => (name, format!("{} · {}", texts.quota_kind, it.url)),
        };
        let id = it.id.clone();
        let remove = Button::new(texts.remove)
            .said(&format!("{}: {name}", texts.remove))
            .kind(Kind::Ghost)
            .size(Size::Xs)
            .build(look, move |app: &mut App| app.agents.quotas.removing = Some(id.clone()));
        line(look, name, Some(&more)).key(format!("quota-{}", it.id)).child(held(look, remove.key("remove")))
    });
    let mut rows: Vec<_> = rows.collect();
    if rows.is_empty() {
        rows.push(line(look, texts.no_quotas, None).key("none"));
    }
    headed("usage-providers", head, card(look, rows))
}

pub fn dialogs(app: &App, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    if let Some(id) = &app.agents.quotas.removing {
        let found = app.spending.here.quotas.iter().find(|it| it.id == *id);
        return Confirm {
            key: "remove-quota",
            title: &texts.remove_quota.replacen("{}", found.map_or("", quota_name), 1),
            why: texts.remove_quota_why,
            lines: Vec::new(),
            cancel: (texts.cancel, |app| app.agents.quotas.removing = None),
            act: Some((texts.remove, |app| {
                if let (Some(id), Some(link)) = (app.agents.quotas.removing.take(), &app.link) {
                    link.quotas(None, Call::RemoveQuota { source: id });
                }
            })),
            harmless: false,
        }
        .show(look, layer);
    }
    let Some(adding) = &app.agents.quotas.adding else { return };
    // The choice opens over the dialog.
    let mut lists = Vec::new();
    let t = &look.theme.t;
    let field = |key: &'static str,
                 label: &str,
                 hint: &str,
                 secret: bool,
                 written,
                 of: fn(&mut Adding) -> &mut TextEdit| {
        let input = TextInput::new(written)
            .label(label)
            .placeholder(hint)
            .disabled(adding.busy)
            .on_edit(move |app: &mut App| of(app.agents.quotas.adding.get_or_insert_default()))
            .on_submit(|app: &mut App, _: &mut Tx| app.add_quota());
        let input = if secret { input.secure() } else { input };
        let input = input.build(&look.theme.kit).key(key).w_full().h(32.0).fill(ground(look));
        input.border(1.0, t.input)
    };
    let named = |name: &str, field: El| {
        let name = text(name.to_owned()).font(font::UI_MEDIUM).color(t.foreground);
        col().w_full().gap(6.0).child(name).child(field)
    };
    let store = adding.from.store.as_deref();
    let picked = source::offered(app, store).then(|| {
        let choose = |app: &mut App, store: Option<String>, tx: &mut Tx| {
            tx.focus_when_shown(if store.is_some() { "quota-place" } else { "quota-token" }, false);
            app.agents.quotas.adding.get_or_insert_default().from.store = store;
        };
        source::pick(app, look, "quota-token-source".into(), texts.quota_token, store, choose, &mut lists)
    });
    let secret = if store.is_some() {
        let label = texts.secret_reference_of.replacen("{}", texts.quota_token, 1);
        let hint = "op://vault/item/field";
        field("quota-place", &label, hint, false, &adding.from.place, |it| &mut it.from.place)
    } else {
        field("quota-token", texts.quota_token, "", true, &adding.token, |it| &mut it.token)
    };
    let secret = row().w_full().gap(6.0).center_y().children(picked).child(secret.w(0.0).grow(1.0));
    let misplaced = adding.from.misplaced().then(|| {
        let said = text(texts.bad_secret_reference).key("misplaced").font(font::SMALL);
        said.color(t.destructive_foreground).wrap().role("alert")
    });
    let secret = col().w_full().gap(4.0).child(secret).children(misplaced);
    let place = app.name_of(&None);
    // Once something else is written, it is no longer about that.
    let wrong = adding.wrong.as_ref().filter(|it| it.0 == adding.written()).map(|(_, it)| {
        let said = text(reason::said(it, texts)).key("wrong").font(font::SMALL);
        said.color(t.destructive_foreground).wrap().role("alert")
    });
    let fields = col()
        .w_full()
        .gap(16.0)
        .child(named(
            texts.quota_url,
            field("quota-url", texts.quota_url, "https://quota.example.com/v1", false, &adding.url, |it| {
                &mut it.url
            }),
        ))
        .child(named(texts.quota_token, secret))
        .child(named(
            texts.quota_label,
            field("quota-label", texts.quota_label, texts.quota_label_hint, false, &adding.label, |it| {
                &mut it.label
            }),
        ))
        .children(wrong);
    let back = |app: &mut App| app.agents.quotas.adding = None;
    let cancel = Button::new(texts.cancel).kind(Kind::Outline).build(look, back);
    let act =
        Button::new(texts.add_source).kind(Kind::Main).enabled(adding.is_ready()).build(look, App::add_quota);
    Sheet {
        key: "add-quota-source",
        title: texts.add_quota_title,
        why: &texts.add_quota_why.replacen("{}", &place, 1),
        width: 448.0,
        body: Some(fields),
        buttons: vec![cancel.key("cancel"), act.key("act")],
        back,
    }
    .bare(look, layer);
    layer.extend(lists);
}

impl Adding {
    #[cfg(debug_assertions)]
    pub fn reading(url: &str, from: SecretReference) -> Self {
        Self { url: TextEdit::new(url), from: Source::of(Some(&from)), ..Self::default() }
    }

    /// The token may be missing, but not the place it should be read from.
    pub fn is_ready(&self) -> bool {
        let placed = self.from.reference().is_none_or(|it| it.is_fine());
        !self.busy && !self.url.text.trim().is_empty() && placed
    }

    fn written(&self) -> Written {
        let from = self.from.reference();
        let mut all = [&self.label, &self.url, &self.token].map(|it| it.text.clone());
        if from.is_some() {
            all[2].clear();
        }
        (all, from)
    }
}

impl App {
    fn add_quota(&mut self) {
        let (Some(adding), Some(link)) = (&mut self.agents.quotas.adding, &self.link) else { return };
        if !adding.is_ready() {
            return;
        }
        adding.busy = true;
        let ([label, url, token], token_from) = adding.written();
        link.quotas(None, Call::AddQuota { label, url, token, token_from });
    }

    /// Whether the one being added was taken. Other answers come in between.
    pub fn quota_answered(&mut self, result: &Result<Vec<QuotaSource>, Failure>) {
        let Some(adding) = self.agents.quotas.adding.as_mut().filter(|it| it.busy) else { return };
        match result {
            Err(failure) => (adding.busy, adding.wrong) = (false, Some((adding.written(), failure.clone()))),
            Ok(all) if all.iter().any(|it| it.url == adding.url.text.trim()) => {
                self.agents.quotas.adding = None
            }
            Ok(_) => {}
        }
    }
}
