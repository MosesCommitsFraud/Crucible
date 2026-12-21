//! The fonts the window writes in: those that come with Crucible, or any installed one. The choice shows each
//! font in itself.

use crucible_kit::Look;
use crucible_theme::{font, fonts, size};
use rune::text::installed_families;
use rune::{Cursor, El, Family, Tx, icon, row, text};
use rune_kit::{Combobox, ComboboxOption};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::app::App;

/// A font chosen by name, or the one that comes with Crucible.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Typeface(pub Option<&'static str>);

impl Serialize for Typeface {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(to)
    }
}

impl<'de> Deserialize<'de> for Typeface {
    /// The names of installed fonts live as long as the program. One that is not installed is kept once.
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let name = Option::<String>::deserialize(from)?;
        Ok(Self(name.filter(|it| !it.trim().is_empty()).map(|name| lasting(&name))))
    }
}

fn lasting(name: &str) -> &'static str {
    match installed_families().iter().find(|it| it.name() == name) {
        Some(found) => found.name(),
        None => Box::leak(name.to_owned().into_boxed_str()),
    }
}

/// For text in the interface, or for code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Interface,
    Code,
}

impl Slot {
    fn bundled(self) -> &'static str {
        match self {
            Self::Interface => fonts::FAMILIES.0,
            Self::Code => fonts::FAMILIES.1,
        }
    }
}

/// What stands in the list for the one that comes with Crucible.
const BUNDLED: &str = "";

impl App {
    pub fn typeface(&self, slot: Slot) -> &'static str {
        let chosen = match slot {
            Slot::Interface => self.settings.font,
            Slot::Code => self.settings.code_font,
        };
        chosen.0.unwrap_or(slot.bundled())
    }

    /// The window writes in the chosen fonts from now on.
    pub fn apply_typefaces(&self, tx: &mut Tx) {
        tx.set_font_families(quoted(self.typeface(Slot::Interface)), quoted(self.typeface(Slot::Code)));
    }

    fn choose_typeface(&mut self, slot: Slot, name: &str, tx: &mut Tx) {
        let chosen = Typeface((name != BUNDLED).then(|| lasting(name)));
        match slot {
            Slot::Interface => self.settings.font = chosen,
            Slot::Code => self.settings.code_font = chosen,
        }
        self.apply_typefaces(tx);
    }
}

/// A name as CSS wants it, since names may hold spaces and commas.
fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The font as a button that opens the list, written in itself.
pub fn choice(app: &App, slot: Slot, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let style = move |name: &'static str| match slot {
        Slot::Interface => font::UI.family(Family::Named(name)),
        Slot::Code => font::CODE.family(Family::Named(name)).lh(20.0),
    };
    let now = app.typeface(slot);
    let bundled = slot.bundled();
    let mut options = vec![ComboboxOption::new(BUNDLED, format!("{bundled} ({})", texts.font_bundled))];
    // Code needs letters of one width. The interface may be written in any font.
    let fits = |it: &&rune::text::InstalledFamily| slot == Slot::Interface || it.monospace();
    let installed = installed_families().iter().filter(fits).filter(|it| it.name() != bundled);
    options.extend(installed.map(|it| ComboboxOption::new(it.name(), it.name())));
    let shown = if now == bundled { options[0].label.clone() } else { now.to_owned() };
    let trigger = row()
        .h(size::AROUND)
        .min_w(160.0)
        .max_w(260.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .fill(theme.raised)
        .hover_fill(theme.line)
        .cursor(Cursor::Pointer)
        .child(text(shown).key("name").font(style(now)).color(theme.text).truncate().shrink())
        .child(rune::spacer())
        .child(icon(&crucible_theme::icons::CHEVRON_DOWN, 14.0).color(theme.muted).a11y_hidden());
    let (key, state): (&str, fn(&mut App) -> &mut rune_kit::ComboboxState) = match slot {
        Slot::Interface => ("font", |app| &mut app.typefaces.interface),
        Slot::Code => ("code-font", |app| &mut app.typefaces.code),
    };
    let current = if now == bundled { BUNDLED } else { now };
    let label = match slot {
        Slot::Interface => texts.font_interface,
        Slot::Code => texts.font_code,
    };
    let held = match slot {
        Slot::Interface => &app.typefaces.interface,
        Slot::Code => &app.typefaces.code,
    };
    let ink = theme.text;
    Combobox::new(key, held, &options, state)
        .label(label)
        .current(Some(current))
        .search_placeholder(texts.search)
        .empty_message(texts.nothing_found)
        .width(300.0)
        .trigger(trigger)
        .render_option(move |option, _| {
            let ink = ink;
            let name = if option.id == BUNDLED { bundled } else { lasting(&option.id) };
            text(option.label.clone()).font(style(name)).color(ink).truncate()
        })
        .on_choose(move |app: &mut App, id, tx| app.choose_typeface(slot, id, tx))
        .build(&theme.kit, layer)
}

/// The open lists.
#[derive(Default)]
pub struct Choosing {
    pub interface: rune_kit::ComboboxState,
    pub code: rune_kit::ComboboxState,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chosen_font_is_kept_by_name_and_the_bundled_one_not_at_all() {
        let settings = crate::settings::Settings {
            code_font: Typeface(Some("Some Mono, \"Quoted\"")),
            ..crate::settings::Settings::default()
        };
        let written = serde_json::to_value(settings).unwrap();
        assert_eq!(written["code_font"], "Some Mono, \"Quoted\"");
        assert!(written.get("font").is_none(), "the bundled one is no choice worth writing down");
        let read: crate::settings::Settings = serde_json::from_value(written).unwrap();
        assert_eq!(read.code_font, settings.code_font);
        assert_eq!(read.font, Typeface(None));
        assert_eq!(quoted("Some Mono, \"Quoted\""), "\"Some Mono, \\\"Quoted\\\"\"");
    }
}
