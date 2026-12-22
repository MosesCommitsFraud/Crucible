//! A field for a secret that is either typed here or read from a password manager.

use crucible_kit::{Button, Kind, Look, Size, field, pictured, working};
use crucible_proto::SecretReference;
use crucible_theme::{icons, programs};
use rune::{Color, El, Icon, Tx, icon, row};
use rune_kit::{SelectOption, headless::Select};

use crate::app::App;
use crate::reason;

/// Whether there is anything to choose from.
pub fn offered(app: &App, chosen: Option<&str>) -> bool {
    chosen.is_some() || !app.secrets.all().is_empty()
}

fn sign(glyph: &'static Icon, look: &Look) -> El {
    icon(glyph, 14.0).color(look.theme.t.muted_foreground).a11y_hidden()
}

/// Typed here, or one of the accounts. Only its sign is shown while it is closed.
pub fn pick(
    app: &App,
    look: &Look,
    key: String,
    label: &str,
    chosen: Option<&str>,
    choose: impl Fn(&mut App, Option<String>, &mut Tx) + Clone + 'static,
    layer: &mut Vec<El>,
) -> El {
    const WIDE: f32 = 50.0;
    let texts = look.texts;
    let stores = app.secrets.all();
    // One that is gone stays what is chosen until something else is.
    let gone = chosen.filter(|id| stores.iter().all(|it| it.id != *id));
    let mut ids = vec![None];
    ids.extend(stores.iter().map(|it| Some(it.id.clone())));
    ids.extend(gone.map(|it| Some(it.to_owned())));
    let named = stores.iter().map(|it| it.name.as_str()).chain(gone);
    let names = std::iter::once(texts.secret_typed).chain(named);
    let options = names.enumerate().map(|(at, it)| SelectOption::new(at.to_string(), it)).collect::<Vec<_>>();
    let current = ids.iter().position(|it| it.as_deref() == chosen).unwrap_or(0);
    let signs: Vec<&'static Icon> = ids
        .iter()
        .map(|it| match it {
            None => &icons::TYPE,
            Some(id) if gone == Some(id) => &icons::KEY_ROUND,
            Some(_) => &programs::ONE_PASSWORD,
        })
        .collect();
    let shown = sign(signs[current], look).absolute(9.0, 6.0);
    let state = app.picks.get(key.as_str()).copied().unwrap_or_default();
    let face = field(look, "", WIDE, state.is_open()).child(shown);
    let place = key.clone();
    let select = Select::new(format!("{key}-choice"))
        .options(options)
        .label(texts.secret_source_of.replacen("{}", label, 1))
        .current(Some(&current.to_string()))
        .open_state(&state, move |app: &mut App| app.picks.entry(place.clone().into()).or_default())
        .on_choose(move |app: &mut App, at, tx| {
            if let Some(id) = at.parse::<usize>().ok().and_then(|it| ids.get(it)) {
                choose(app, id.clone(), tx);
            }
        });
    let inks = look.clone();
    pictured(look, select, face, WIDE, move |at| signs.get(at).map(|it| sign(it, &inks)), layer)
}

/// Asks the password manager now, so that a mistake shows here and not only once an agent starts.
pub fn check(app: &App, look: &Look, of: SecretReference, label: &str) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let known = app.secrets.checked(&of);
    let said = match known {
        None => texts.check_secret.to_owned(),
        Some(None) => texts.checking_secret.to_owned(),
        Some(Some(Ok(()))) => texts.secret_read.to_owned(),
        Some(Some(Err(failure))) => reason::said(failure, texts),
    };
    let glyph = match known {
        Some(Some(Ok(()))) => &icons::CHECK,
        Some(Some(Err(_))) => &icons::ALERT_TRIANGLE,
        _ => &icons::REFRESH,
    };
    let ink: Option<Color> = match known {
        Some(Some(Ok(()))) => Some(t.success),
        Some(Some(Err(_))) => Some(t.destructive),
        _ => None,
    };
    let named = format!("{}: {said}", texts.check_named.replacen("{}", label, 1));
    let button = Button::sign(glyph, &said)
        .said(&named)
        .kind(Kind::GhostMuted)
        .size(Size::Micro)
        .sign_size(12.0)
        .enabled(app.link.is_some() && !matches!(known, Some(None)));
    let button = match ink {
        Some(ink) => button.ink(ink),
        None => button,
    };
    let button =
        if matches!(known, Some(None)) { button.before(working(look, t.muted_foreground)) } else { button };
    let button = button.build(look, move |app: &mut App| app.check_secret(of.clone()));
    row().key("check").h(28.0).center_y().child(button.key("check-now"))
}
