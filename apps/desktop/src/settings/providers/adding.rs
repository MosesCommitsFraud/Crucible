//! One more account, or the first one of an agent that is not there yet: which one it is, who it is, and how it starts.

mod fields;
mod registry;

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::Account;
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, FocusGroupAxis, Tx, col, icon, row, text};

use super::super::lines::hint;
use super::update;
use crate::agents::adding::{Draft, What};
use crate::app::App;
use crate::emblem;
use crate::reason;
use crate::sheet::Sheet;
use crate::steps::steps;

const WIDTH: f32 = 768.0;
/// They stand below the others, as few use them.
const SELDOM: [&str; 2] = ["fx", "kiro"];

/// The agents one can choose from, each with the login its program has by itself.
fn agents(app: &App, seldom: bool) -> impl Iterator<Item = &Account> {
    app.accounts.iter().filter(move |it| !it.own && SELDOM.contains(&it.provider.as_str()) == seldom)
}

/// Whether another account of the agent can be had now.
fn takes_more(it: &Account) -> bool {
    it.signs_in && !it.only && !it.missing && !it.unused()
}

fn known<'a>(app: &'a App, draft: &Draft) -> Option<&'a Account> {
    let What::Known(provider) = &draft.what else { return None };
    app.accounts.iter().find(|it| !it.own && it.provider == *provider)
}

impl App {
    /// The next step, unless all there is to do for the agent stands on its page.
    fn next_step_of_adding(&mut self, tx: &mut Tx) {
        let Some(draft) = &self.agents.draft else { return };
        match known(self, draft).filter(|it| !takes_more(it)).map(|it| it.id.clone()) {
            Some(id) => {
                self.agents.draft = None;
                self.list_account(&id);
            }
            None => self.draft_on(tx),
        }
    }

    /// Signs in to another account at once. It gets a name by itself.
    pub fn sign_in_anew(&mut self, tx: &mut Tx) {
        let Some(What::Known(provider)) = self.agents.draft.take().map(|it| it.what) else { return };
        self.add_account(&provider, tx);
    }
}

pub fn dialogs(app: &App, look: &Look, layer: &mut Vec<El>) {
    update::dialog(app, look, layer);
    super::quotas::dialogs(app, look, layer);
    let Some(draft) = &app.agents.draft else { return };
    let texts = look.texts;
    let body = match draft.step {
        0 => which(app, draft, look),
        1 => fields::identity(app, draft, look, layer),
        _ => fields::config(app, draft, look),
    };
    let failed = draft.failed.as_ref().map(|it| trouble(&reason::said(it, texts), look).key("failed"));
    let free = !draft.busy();
    let back = |app: &mut App| app.agents.draft = None;
    let mut buttons = Vec::new();
    if draft.step == 0 {
        buttons.push(button(texts.cancel, Kind::GhostMuted, free).build(look, back).key("cancel"));
    } else {
        let step = draft.step - 1;
        let back =
            button(texts.back, Kind::Outline, free).build(look, move |app: &mut App| app.draft_back(step));
        buttons.push(back.key("back"));
    }
    let codex = known(app, draft).filter(|it| draft.step == 0 && it.provider == "codex" && takes_more(it));
    if let Some(codex) = codex {
        let own = button(texts.configure_manually, Kind::Outline, free).build(look, App::next_step_of_adding);
        let name = texts.sign_in_to.replacen("{}", &codex.name, 1);
        let act = button(&name, Kind::Main, free && app.link.is_some()).build(look, App::sign_in_anew);
        buttons.extend([own.key("manually"), act.key("act")]);
    } else {
        let last = draft.step == draft.last();
        let name = match &draft.what {
            _ if draft.asking => texts.adding_provider,
            _ if !last => texts.next,
            What::Listed(_) | What::ById => texts.continue_to_sign_in,
            _ => texts.add_instance,
        };
        let act = button(name, Kind::Main, free && (!last || app.link.is_some()));
        buttons.push(act.build(look, App::next_step_of_adding).key("act"));
    }
    let past = |at: usize, what: String| (draft.step > at && !what.is_empty()).then_some(what);
    let label = draft.get(crate::agents::adding::Field::Label).text.trim().to_owned();
    let mut all = vec![
        (texts.provider, past(0, draft.chosen(&app.accounts, texts.local_acp))),
        (texts.step_identity, past(1, label)),
    ];
    match &draft.what {
        What::Known(_) => all.push((texts.step_config, None)),
        What::Listed(_) | What::ById => all.push((texts.sign_in, None)),
        What::Local => {}
    }
    let steps = steps(&all, draft.step, false, (!draft.busy()).then_some(App::draft_back), look);
    Sheet {
        key: "add-provider",
        title: texts.add_provider,
        why: &texts.add_provider_on.replacen("{}", &app.name_of(&None), 1),
        width: WIDTH,
        body: Some(col().w_full().gap(8.0).child(body).children(failed)),
        buttons,
        back,
    }
    .guided_closable(steps, look, layer);
}

fn button(name: &str, kind: Kind, free: bool) -> Button<'_> {
    Button::new(name).kind(kind).size(Size::Sm).enabled(free)
}

/// The first step.
fn which(app: &App, draft: &Draft, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let title = text(texts.provider).key("which").font(font::UI_MEDIUM).color(t.foreground);
    let all = options(agents(app, false), draft, texts.provider, look).key("agents");
    let found = known(app, draft);
    let said = match found {
        Some(it) if it.missing => Some(texts.program_missing_detail),
        Some(it) if !takes_more(it) => Some(texts.one_account_only),
        _ => None,
    };
    let said = said.map(|it| text(it).key("said").font(font::SMALL).color(t.muted_foreground).wrap().px(2.0));
    let warned = found.filter(|it| ["claude", "codex"].contains(&it.provider.as_str()) && takes_more(it));
    let warned = warned.filter(|it| !it.signed_out && it.problem.is_none());
    let warned = warned.map(|it| hint(look, &texts.many_accounts.replacen("{}", &it.name, 1)).key("many"));
    let name = if draft.more { texts.show_less } else { texts.show_more_text };
    let sign = if draft.more { &icons::CHEVRON_UP } else { &icons::CHEVRON_DOWN };
    let fold = Button::new(name)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .after(sign)
        .build(look, App::unfold_providers)
        .key("fold");
    let fold = row().key("fold-place").w_full().pt(8.0).child(fold);
    let more = draft.more.then(|| {
        let seldom = agents(app, true).next().is_some();
        let seldom =
            seldom.then(|| options(agents(app, true), draft, texts.more_providers, look).key("seldom"));
        let line = || row().h(1.0).w(0.0).grow(1.0).fill(t.border.alpha(t.border.a * 0.7));
        let or = text(texts.or_registry).font(font::SMALL).color(t.muted_foreground);
        let or = row().key("or").w_full().gap(12.0).center_y().child(line()).child(or).child(line());
        let below = registry::section(app, draft, look);
        col().key("more").w_full().pt(16.0).gap(16.0).children(seldom).child(or).child(below)
    });
    col().w_full().gap(8.0).child(title).child(all).children(said).children(warned).child(fold).children(more)
}

fn trouble(said: &str, look: &Look) -> El {
    let said = text(said.to_owned()).font(font::SMALL).color(look.theme.error);
    said.wrap().wrap_anywhere().role("alert")
}

/// Two of them side by side.
fn options<'a>(all: impl Iterator<Item = &'a Account>, draft: &Draft, label: &str, look: &Look) -> El {
    let chosen = if let What::Known(it) = &draft.what { it.as_str() } else { "" };
    let mut first = None;
    let mut there = false;
    let all: Vec<_> = all
        .map(|it| {
            first.get_or_insert_with(|| it.provider.clone());
            there |= it.provider == chosen;
            option(it, it.provider == chosen, look)
        })
        .collect();
    let mut rows = Vec::new();
    let mut all = all.into_iter();
    while let Some(first) = all.next() {
        let second = all.next().unwrap_or_else(|| row().w(0.0).grow(1.0));
        rows.push(row().key(format!("row-{}", rows.len())).w_full().gap(12.0).child(first).child(second));
    }
    let active = if there { chosen.to_owned() } else { first.unwrap_or_default() };
    col()
        .w_full()
        .gap(12.0)
        .role("radiogroup")
        .label(label.to_owned())
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Both)
        .focus_group_active(format!("agent-{active}"))
        .children(rows)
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
        .on_press(move |app: &mut App| app.draft_what(What::Known(provider.clone())))
}
