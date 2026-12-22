//! Where a provider runs, whether its program is there, and whose login it has.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::Account;
use crucible_theme::font;
use rune::{El, Tx, col, row, text};

use super::super::lines::{held, line, line_drawn};
use super::{detail, update};
use crate::app::App;
use crate::usage::provider_name;

/// Of what stands beside the words about the program.
const WIDE: f32 = 224.0;

pub fn rows(app: &App, account: &Account, look: &Look) -> Vec<El> {
    let first = managed(app, account).then(|| [place(app, look), program(app, account, look)]);
    first.into_iter().flatten().chain([login(app, account, look)]).collect()
}

/// Whether Crucible sees to the program itself. Where the user names one, it is theirs.
pub fn managed(app: &App, account: &Account) -> bool {
    let named = account.setup.as_deref().is_some_and(|it| !it.program.is_empty());
    let known = ["claude", "codex"].contains(&account.provider.as_str())
        || app.agents.care.installs.iter().any(|it| it.provider == account.provider);
    known && !named && account.setup.is_some()
}

fn place(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let here = text(app.name_of(&None)).key("here").font(font::SMALL).color(look.theme.t.muted_foreground);
    line(look, texts.environment, Some(texts.device_detail)).key("device").child(here.truncate())
}

fn program(app: &App, account: &Account, look: &Look) -> El {
    let texts = look.texts;
    let detail = texts.program_detail.replacen("{}", &provider_name(&account.provider, look), 1);
    let said = if account.missing { texts.program_not_there } else { texts.program_there };
    let said = text(said).key("said").font(font::SMALL).color(look.theme.t.muted_foreground).role("status");
    let act = account.missing.then(|| update::act(app, account, false, look)).flatten();
    // The room for the button stays, so that nothing moves once it is needed.
    let act = row().key("act").w_full().min_h(28.0).justify_end().children(act);
    let control = col().key("control").w(WIDE).gap(20.0).items_end().child(said).child(act);
    line(look, texts.runtime, Some(&detail)).key("program").child(control)
}

/// What can be done with its login. The program itself signs the user in.
fn login(app: &App, account: &Account, look: &Look) -> El {
    let texts = look.texts;
    if !account.signs_in {
        return line(look, texts.account, Some(texts.own_login_detail)).key("own-login");
    }
    let out = account.signed_out || account.problem.is_some();
    let (detail, act) = match () {
        () if account.missing => (texts.program_missing_detail, texts.sign_in),
        () if out => (texts.sign_in_detail, texts.sign_in),
        () => (texts.is_signed_in, texts.change_login),
    };
    let id = account.id.clone();
    let act = Button::new(act)
        .kind(Kind::Outline)
        .size(Size::Sm)
        .enabled(app.link.is_some() && !account.missing && !account.off())
        .build(look, move |app: &mut App, tx: &mut Tx| app.start_signing(&id, tx))
        .key("sign-in");
    let id = account.id.clone();
    let leave = account.signs_out.then(|| {
        let leave = Button::new(texts.sign_out).kind(Kind::Ghost).size(Size::Sm);
        let leave = leave.enabled(app.link.is_some() && !app.agents.checking);
        leave.build(look, move |app: &mut App| app.agents.leaving = Some(id.clone())).key("sign-out")
    });
    let acts = row().key("acts").gap(6.0).center_y().child(held(look, act));
    let acts = acts.children(leave.map(|it| held(look, it)));
    let Some(email) = account.email.as_deref().filter(|_| !out) else {
        return line(look, texts.account, Some(detail)).key("account").child(acts);
    };
    let first = text(texts.signed_in_as).key("as").font(font::SMALL).color(look.theme.t.muted_foreground);
    let whose = row().key("whose").flex_wrap().gap(6.0).center_y().child(first);
    line_drawn(look, texts.account, Some(whose.child(detail::whose(app, email, look).my(-3.0))), None, None)
        .key("account")
        .child(acts)
}
