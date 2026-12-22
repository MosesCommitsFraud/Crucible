//! The page about this computer as others see it: its name and picture, the daemon, and how another one gets in.

use crucible_kit::{Button, Kind, Look, Size, Texts};
use crucible_theme::font;
use rune::{El, Tx, icon, row, spacer, text};

use crate::app::{App, Connection};
use crate::settings::{card, headed, line};
use crate::{daemon, environments, machine, reason};

/// What is written on another computer to reach this one.
fn address(app: &App) -> String {
    app.user.as_ref().map_or_else(|| app.here.clone(), |user| format!("{user}@{}", app.here))
}

/// Who is signed in here, if the name can stand in an address.
pub fn user() -> Option<String> {
    let user = ["USER", "USERNAME"].into_iter().find_map(|it| std::env::var(it).ok());
    user.filter(|it| !it.is_empty() && !it.contains(char::is_whitespace))
}

/// The version of the daemon and since when it runs, or why it says nothing.
fn version(app: &App, texts: &Texts) -> String {
    let known = app.daemon.version.clone().unwrap_or_else(|| texts.version_unknown.to_owned());
    match (&app.machine.known, &app.connection) {
        (_, Connection::Broken) => texts.database_broken.to_owned(),
        (_, Connection::Lost) => texts.disconnected.to_owned(),
        (Some((status, _)), _) => {
            format!("{known} · {}", machine::running(status.started, app.now, texts))
        }
        _ => match &app.machine.failed {
            Some(failure) => format!("{known} · {}", reason::said(failure, texts)),
            None => known,
        },
    }
}

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let sign = icon(app.picture_of(&None), 16.0).key("sign").color(t.foreground).a11y_hidden();
    let head = row()
        .key("head")
        .w_full()
        .min_h(28.0)
        .px(16.0)
        .gap(8.0)
        .center_y()
        .child(sign)
        .child(
            text(app.name_of(&None)).key("title").font(font::SECTION).color(t.foreground).truncate().shrink(),
        )
        .child(spacer())
        .child(environments::more(app, &None, look, layer));
    let newer = daemon::replaces(app, look);
    let newer = newer.unwrap_or_else(|| {
        let current = app.connection == Connection::Connected;
        let said = if current { texts.up_to_date } else { "" };
        text(said).key("current").font(font::SMALL).color(t.muted_foreground)
    });
    let address = address(app);
    let copied = address.clone();
    let copy = Button::new(texts.copy)
        .kind(Kind::Outline)
        .size(Size::Sm)
        .build(look, move |_: &mut App, tx: &mut Tx| tx.copy(copied.clone()))
        .key("copy");
    let rows = vec![
        line(look, texts.version, Some(&version(app, texts))).key("version").child(newer),
        line(look, texts.network_access, Some(texts.network_access_detail)).key("network"),
        line(look, texts.ssh_address, Some(&texts.ssh_address_detail.replacen("{}", &address, 1)))
            .key("address")
            .child(copy),
    ];
    vec![headed("access", head, card(look, rows))]
}
