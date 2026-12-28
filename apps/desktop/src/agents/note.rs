//! What is wrong with the agent of the open thread or of a new one, on the pill above the field.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::Account;
use crucible_theme::icons;
use rune::Tx;

use crate::app::{App, Connection};
use crate::banner::{Note, Rank, act, close};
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
        let home = self.elsewhere().map(|it| it.address.clone());
        self.check_accounts_at(&home);
    }
}

/// Nothing while all is well, or once it was put away.
pub fn note(app: &App, look: &Look) -> Option<Note> {
    let (t, texts) = (&look.theme.t, look.texts);
    let account = app.troubled()?;
    let bad = account.missing || account.signed_out;
    let here = app.elsewhere().is_none();
    let named = |it: &str| it.replacen("{}", &account.name, 1);
    let title = if account.signed_out { named(texts.is_unauthenticated) } else { account.name.clone() };
    let detail = match &account.problem {
        _ if account.missing && here => Some(named(texts.setup_installs)),
        // The way to sign in stands beside it.
        _ if account.signed_out && (here || account.signs_in) => None,
        Some(problem) => Some(problem.clone()),
        None => Some(named(texts.provider_unavailable)),
    };
    let checking = here && app.agents.checking;
    // The settings are those of this computer.
    let setup = here.then(|| {
        let id = account.id.clone();
        act(look, "setup", texts.open_provider_setup).on_press(move |app: &mut App| {
            app.show_page(Page::Agents);
            app.list_account(&id);
        })
    });
    let there =
        app.elsewhere().map(|it| it.address.clone()).filter(|_| account.signed_out && account.signs_in);
    let sign = there.map(|home| {
        let id = account.id.clone();
        act(look, "sign-in", texts.sign_in).on_press(move |app: &mut App, tx: &mut Tx| {
            app.start_signing_at(Some(home.clone()), &id, tx);
        })
    });
    let says = if checking { texts.refreshing_provider } else { texts.refresh_provider };
    let refresh = Button::sign(&icons::REFRESH, says)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .enabled(app.link.is_some() && !checking)
        .build(look, |app: &mut App, _: &mut Tx| app.check_the_account())
        .key("refresh");
    let away = close(look, "dismiss", texts.dismiss_provider_note).on_press(App::put_note_away);
    let icon = (&icons::INFO, if bad { t.destructive } else { t.warning_foreground });
    let note = Note::new("provider-note", icon, title).rank(Rank::Stops);
    let note = Note { detail, ..note };
    Some(note.acts(setup.into_iter().chain(sign).chain([refresh, away]).collect()))
}
