//! What is wrong with the agent of the open thread or of a new one, over the conversation.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Account, Call};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Tx, col, icon, row, text};

use crate::app::{App, Connection};
use crate::settings::Page;

/// One account in one state. Another one is said even if this was put away.
pub type Said = (Option<String>, String, Option<String>);

impl App {
    fn troubled(&self) -> Option<&Account> {
        let account = self.account().filter(|_| self.connection == Connection::Connected)?;
        let wrong = account.missing || account.signed_out || account.problem.is_some();
        (wrong && !account.off() && !self.agents.put_away.contains(&self.said_of(account))).then_some(account)
    }

    fn said_of(&self, account: &Account) -> Said {
        let home = self.elsewhere().map(|it| it.address.to_string());
        (home, account.id.clone(), account.problem.clone())
    }

    fn put_note_away(&mut self) {
        if let Some(said) = self.troubled().map(|it| self.said_of(it)) {
            self.agents.put_away.insert(said);
        }
    }

    fn check_the_account(&mut self) {
        match self.elsewhere().map(|it| it.address.to_string()) {
            None => self.check_accounts(),
            Some(home) => {
                if let Some(link) = &self.link {
                    link.accounts_at(Some(&home), Call::CheckAccounts);
                }
            }
        }
    }
}

/// Where the user can do something about it, the way there. The settings are those of this computer.
fn setup(account: &Account, look: &Look) -> El {
    let id = account.id.clone();
    row()
        .key("setup")
        .h(size::TARGET)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(look.texts.open_provider_setup)
        .focusable(true)
        .focus_ring(2.0, 2.0, look.focus)
        .child(text(look.texts.open_provider_setup).font(font::UI_MEDIUM).color(look.theme.t.foreground))
        .on_press(move |app: &mut App| {
            app.show_page(Page::Agents);
            app.list_account(&id);
        })
}

/// Nothing while all is well, or once it was put away.
pub fn note(app: &App, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let account = app.troubled()?;
    let bad = account.missing || account.signed_out;
    let (ink, words) =
        if bad { (t.destructive, t.destructive_foreground) } else { (t.warning, t.warning_foreground) };
    let here = app.elsewhere().is_none();
    let named = |it: &str| it.replacen("{}", &account.name, 1);
    let title = if account.signed_out { texts.is_unauthenticated } else { texts.provider_status };
    let detail = match &account.problem {
        _ if account.missing && here => named(texts.setup_installs),
        _ if account.signed_out && here => texts.setup_signs_in.to_owned(),
        Some(problem) => problem.clone(),
        None => named(texts.provider_unavailable),
    };
    let checking = here && app.agents.checking;
    let refresh = Button::new(if checking { texts.refreshing_provider } else { texts.refresh_provider })
        .glyph(&icons::REFRESH)
        .kind(Kind::Outline)
        .size(Size::Xs)
        .enabled(app.link.is_some() && !checking)
        .build(look, |app: &mut App, _: &mut Tx| app.check_the_account())
        .key("refresh");
    let acts = row().key("acts").w_full().flex_wrap().gap(12.0).center_y().justify_end();
    let acts = acts.children(here.then(|| setup(account, look))).child(refresh);
    let said = text(detail.clone())
        .key("detail")
        .font(font::UI)
        .color(words.alpha(words.a * 0.8))
        .wrap()
        .wrap_anywhere()
        .max_lines(3)
        .help(detail);
    let content = col()
        .key("said")
        .min_w(0.0)
        .shrink()
        .gap(2.0)
        .child(text(named(title)).key("title").font(font::UI_MEDIUM).color(words).wrap())
        .child(col().w_full().gap(8.0).child(said).child(acts));
    let away = Button::sign(&icons::X, texts.dismiss_provider_note)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .build(look, App::put_note_away)
        .key("dismiss");
    let line = font::UI.line_height;
    let sign = icon(&icons::INFO, size::ICON).color(ink).a11y_hidden();
    Some(
        row()
            .key("provider-note")
            .role("alert")
            .min_w(0.0)
            .shrink()
            .px(14.0)
            .pt(14.0)
            .pb(12.0)
            .gap(8.0)
            .items_start()
            .radius(size::CARD_RADIUS)
            .fill(ink.alpha(0.04))
            .border(1.0, ink.alpha(0.32))
            .child(row().h(line).center_y().child(sign))
            .child(content)
            .child(row().h(line).center_y().child(away)),
    )
}
