//! One more account, or the first one of an agent that is not there yet.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::Account;
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, FocusGroupAxis, Tx, col, icon, row, text};

use super::update;
use crate::app::App;
use crate::emblem;
use crate::sheet::Sheet;

/// The agents one can choose from, each with the login its program has by itself.
fn agents(app: &App) -> impl Iterator<Item = &Account> {
    app.accounts.iter().filter(|it| !it.own)
}

/// Whether another account of the agent can be had now.
fn takes_more(it: &Account) -> bool {
    it.signs_in && !it.only && !it.missing && !it.unused()
}

impl App {
    pub fn choose_provider(&mut self, tx: &mut Tx) {
        let first = agents(self).next().map(|it| it.provider.clone());
        if let Some(first) = &first {
            tx.focus_when_shown(format!("agent-{first}"), false);
        }
        self.agents.choosing = first;
    }

    fn take_provider(&mut self, tx: &mut Tx) {
        let Some(provider) = self.agents.choosing.take() else { return };
        let Some(found) = agents(self).find(|it| it.provider == provider) else { return };
        if takes_more(found) {
            self.add_account(&provider, tx);
        } else {
            // What it takes to use it is on its page.
            let id = found.id.clone();
            self.list_account(&id);
        }
    }
}

pub fn dialogs(app: &App, look: &Look, layer: &mut Vec<El>) {
    update::dialog(app, look, layer);
    let Some(chosen) = &app.agents.choosing else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    let title = text(texts.provider).key("which").font(font::UI_MEDIUM).color(t.foreground);
    let all: Vec<_> = agents(app).map(|it| option(it, it.provider == *chosen, look)).collect();
    let mut rows = Vec::new();
    let mut all = all.into_iter();
    while let Some(first) = all.next() {
        let second = all.next().unwrap_or_else(|| row().w(0.0).grow(1.0).px(12.0));
        rows.push(row().key(format!("row-{}", rows.len())).w_full().gap(8.0).child(first).child(second));
    }
    let list = col()
        .key("agents")
        .w_full()
        .gap(8.0)
        .role("radiogroup")
        .label(texts.provider)
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Both)
        .focus_group_active(format!("agent-{chosen}"))
        .children(rows);
    let found = agents(app).find(|it| it.provider == *chosen);
    let more = found.is_some_and(takes_more);
    let said = match found {
        Some(it) if it.missing => texts.program_missing_detail,
        Some(_) if more => texts.add_account_detail,
        _ => texts.one_account_only,
    };
    let said = text(said).key("said").font(font::SMALL).color(t.muted_foreground).wrap();
    let back = |app: &mut App| app.agents.choosing = None;
    let button = |name, kind| Button::new(name).kind(kind).size(Size::Sm);
    let act = if more { texts.add_account } else { texts.next };
    let act = button(act, Kind::Main).enabled(app.link.is_some()).build(look, App::take_provider);
    let cancel = button(texts.cancel, Kind::GhostMuted).build(look, back);
    Sheet {
        key: "add-provider",
        title: texts.add_provider,
        why: texts.add_provider_detail,
        width: 576.0,
        body: Some(col().gap(8.0).child(title).child(list).child(said)),
        buttons: vec![cancel.key("cancel"), act.key("act")],
        back,
    }
    .fill(|_, _, _| false, look, layer);
}

fn option(account: &Account, on: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let dark = look.theme.dark;
    let provider = account.provider.clone();
    let name = text(account.name.clone()).font(font::UI_MEDIUM).color(t.foreground).truncate();
    let check = on.then(|| {
        let check = icon(&icons::CHECK, 14.0).color(t.primary_foreground);
        row().key("check").size(20.0, 20.0).center().radius(10.0).fill(t.primary).child(check).a11y_hidden()
    });
    let (fill, hover, edge) = match (on, dark) {
        (true, _) => {
            let fill = t.primary.alpha(if dark { 0.15 } else { 0.08 });
            (fill, fill, (2.0, t.primary))
        }
        (_, true) => (Color::WHITE.alpha(0.03), Color::WHITE.alpha(0.05), (1.0, Color::WHITE.alpha(0.05))),
        (_, false) => (t.card, t.muted, (1.0, Color::BLACK.alpha(0.05))),
    };
    let sign = row().size(20.0, 20.0).center().child(emblem::agent(&account.provider, look, size::ICON));
    row()
        .key(format!("agent-{}", account.provider))
        .w(0.0)
        .grow(1.0)
        .h(44.0)
        .px(12.0)
        .gap(12.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .fill(fill)
        .hover(hover)
        .border(edge.0, edge.1)
        .cursor(Cursor::Pointer)
        .role("radio")
        .label(account.name.clone())
        .checked(on)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(sign)
        .child(row().grow(1.0).w(0.0).child(name))
        .children(check)
        .on_press(move |app: &mut App| app.agents.choosing = Some(provider.clone()))
}
