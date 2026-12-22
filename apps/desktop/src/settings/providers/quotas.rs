//! The servers that say what is left of quotas, and the window in which one is added.

use crucible_kit::{Button, Kind, Look, Size, ground};
use crucible_proto::{Call, Failure, QuotaSource};
use crucible_theme::{font, icons};
use rune::{El, TextEdit, Tx, col, row, text};
use rune_kit::TextInput;

use crate::app::App;
use crate::confirm::Confirm;
use crate::reason;
use crate::settings::lines::{card, headed, held, line};
use crate::sheet::Sheet;
use crate::usage::quota_name;

/// One that is being added.
#[derive(Default)]
pub struct Adding {
    url: TextEdit,
    token: TextEdit,
    label: TextEdit,
    busy: bool,
    wrong: Option<([String; 3], Failure)>,
}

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
    let t = &look.theme.t;
    let field = |key: &'static str,
                 label: &str,
                 hint: &str,
                 secret: bool,
                 written,
                 of: fn(&mut Adding) -> &mut TextEdit| {
        let name = text(label.to_owned()).font(font::UI_MEDIUM).color(t.foreground);
        let input = TextInput::new(written)
            .label(label)
            .placeholder(hint)
            .disabled(adding.busy)
            .on_edit(move |app: &mut App| of(app.agents.quotas.adding.get_or_insert_default()))
            .on_submit(|app: &mut App, _: &mut Tx| app.add_quota());
        let input = if secret { input.secure() } else { input };
        let input = input.build(&look.theme.kit).key(key).w_full().h(32.0).fill(ground(look));
        col().w_full().gap(6.0).child(name).child(input.border(1.0, t.input))
    };
    let place = app.name_of(&None);
    // Once something else is written, it is no longer about that.
    let wrong = adding.wrong.as_ref().filter(|it| it.0 == adding.written()).map(|(_, it)| {
        let said = text(reason::said(it, texts)).key("wrong").font(font::SMALL);
        said.color(t.destructive_foreground).wrap().role("alert")
    });
    let fields = col()
        .w_full()
        .gap(16.0)
        .child(field(
            "quota-url",
            texts.quota_url,
            "https://quota.example.com/v1",
            false,
            &adding.url,
            |it| &mut it.url,
        ))
        .child(field("quota-token", texts.quota_token, "", true, &adding.token, |it| &mut it.token))
        .child(field("quota-label", texts.quota_label, texts.quota_label_hint, false, &adding.label, |it| {
            &mut it.label
        }))
        .children(wrong);
    let back = |app: &mut App| app.agents.quotas.adding = None;
    let cancel = Button::new(texts.cancel).kind(Kind::Outline).build(look, back);
    let ready = !adding.busy && !adding.url.text.trim().is_empty();
    let act = Button::new(texts.add_source).kind(Kind::Main).enabled(ready).build(look, App::add_quota);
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
}

impl Adding {
    fn written(&self) -> [String; 3] {
        [&self.label, &self.url, &self.token].map(|it| it.text.clone())
    }
}

impl App {
    fn add_quota(&mut self) {
        let (Some(adding), Some(link)) = (&mut self.agents.quotas.adding, &self.link) else { return };
        if adding.busy || adding.url.text.trim().is_empty() {
            return;
        }
        adding.busy = true;
        let [label, url, token] = adding.written();
        link.quotas(None, Call::AddQuota { label, url, token });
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
