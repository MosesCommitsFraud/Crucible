//! When the agent at hand has used up its subscription for now, the others that can work are offered.

use crucible_kit::{Look, word};
use crucible_theme::{font, icons, size};
use rune::{El, icon, row, spacer, text};

use crate::app::App;
use crate::usage::from_now;

/// How many other agents are offered at most.
const OFFERED: usize = 2;

/// Above the field of the message, while the agent at hand cannot work.
pub fn bar(app: &App, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let account = app.account()?;
    if !app.used_up(&account.id) {
        return None;
    }
    let now = (app.clock)();
    let again = app.tightest(&account.id).and_then(|it| it.resets).filter(|it| *it > now);
    let said = match again {
        Some(at) => {
            let when = from_now(at - now, texts);
            texts.limit_reached_until.replacen("{}", &account.name, 1).replacen("{}", &when, 1)
        }
        None => texts.limit_reached.replace("{}", &account.name),
    };
    let others = app.accounts_here().iter().filter(|it| {
        it.id != account.id
            && it.problem.is_none()
            && it.same_as.is_none()
            && !it.missing
            && !app.used_up(&it.id)
    });
    let offers = others.take(OFFERED).map(|it| {
        let id = it.id.clone();
        word(look, &texts.continue_with.replace("{}", &it.name))
            .key(format!("with-{}", it.id))
            .on_press(move |app: &mut App| app.continue_with(&id))
    });
    Some(
        row()
            .key("used-up")
            .w_full()
            .min_h(size::ROW + 8.0)
            .pl(14.0)
            .pr(8.0)
            .gap(8.0)
            .center_y()
            .child(icon(&icons::ALERT_TRIANGLE, size::ICON).color(theme.attention).a11y_hidden())
            .child(text(said).key("said").font(font::UI).color(theme.text).wrap().w(0.0).grow(1.0))
            .child(spacer())
            .children(offers),
    )
}
