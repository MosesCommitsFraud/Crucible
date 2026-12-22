//! A theme as it is written down. The format is that of DevBench and T3 Code, see THIRD_PARTY_NOTICES.md, so that a
//! theme made there can be used here and the other way round. Files of earlier versions of Crucible hold eight
//! colours for each version and are still read.

use crucible_kit::Texts;
use crucible_theme::{Both, Colors, Eight, Named, Role, Tone};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::storage;

/// The format of the files. A newer one may mean something else.
pub const VERSION: u64 = 1;
/// The longest name, in characters.
pub const NAME: usize = 48;
/// No file with a theme is anywhere near as large, in bytes.
pub const LARGEST: u64 = 256 * 1024;
/// Names a file may not take as its own, since elsewhere they mean a theme that comes with the program.
const TAKEN: [&str; 8] = ["system", "light", "dark", "grove", "ocean", "ember", "iris", "orchid"];

/// Several themes that belong together, such as all of one extension.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Collection {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// Which theme it is, whatever its name.
    pub key: String,
    pub name: String,
    /// The version it was made in first, which is always there.
    pub dark: bool,
    pub halves: Both<Option<Colors>>,
    pub collection: Option<Collection>,
    /// It was made from two colours, and the rest follows from them.
    pub managed: bool,
}

/// Why a file gives no theme.
#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    Unreadable,
    /// It is this large, and was not read.
    Large(u64),
    /// It is for VS Code and has no colour for the ground.
    NoGround,
    /// There are too many copies of this one.
    Copies(String),
    NotJson,
    NotAnObject,
    Version,
    Name,
    Appearance,
    NoColors,
    Empty,
    Role(String),
    Color(String),
    Key,
    Reserved(String),
    Collection,
    Variants,
}

impl Fault {
    pub fn said(&self, texts: &Texts) -> String {
        match self {
            Self::Unreadable => texts.theme_unreadable.into(),
            Self::Large(it) => {
                let [size, limit] = [*it, LARGEST].map(|it| bytes(it, texts));
                texts.theme_too_large.replacen("{}", &size, 1).replacen("{}", &limit, 1)
            }
            Self::NoGround => texts.theme_without_ground.into(),
            Self::Copies(it) => texts.theme_too_many_copies.replace("{}", it),
            Self::NotJson => texts.theme_not_json.into(),
            Self::NotAnObject => texts.theme_not_an_object.into(),
            Self::Version => texts.theme_version.replace("{}", &VERSION.to_string()),
            Self::Name => texts.theme_without_name.into(),
            Self::Appearance => texts.theme_without_appearance.into(),
            Self::NoColors => texts.theme_without_colors.into(),
            Self::Empty => texts.theme_empty.into(),
            Self::Role(it) => texts.theme_unknown_role.replace("{}", it),
            Self::Color(it) => texts.theme_bad_color.replace("{}", it),
            Self::Key => texts.theme_bad_id.into(),
            Self::Reserved(it) => texts.theme_reserved.replace("{}", it),
            Self::Collection => texts.theme_bad_collection.into(),
            Self::Variants => texts.theme_bad_variants.into(),
        }
    }
}

impl Theme {
    /// The colours of one version, if it has it.
    pub fn half(&self, dark: bool) -> Option<&Colors> {
        self.halves.of(dark).as_ref()
    }

    pub fn read(content: &str) -> Result<Self, Fault> {
        let value = serde_json::from_str(content).map_err(|_| Fault::NotJson)?;
        Self::of(&value, true)
    }

    /// `strict` for a file somebody else made. What this window has kept itself is taken as far as it is known, so
    /// that nothing is lost where a newer version knew more.
    pub fn of(value: &Value, strict: bool) -> Result<Self, Fault> {
        let file = value.as_object().ok_or(Fault::NotAnObject)?;
        if file.get("version").and_then(Value::as_u64) != Some(VERSION) {
            return Err(Fault::Version);
        }
        if file.contains_key("frame") || file.contains_key("dark") || file.contains_key("light") {
            return eight(file);
        }
        let name = file.get("name").and_then(Value::as_str).and_then(label).ok_or(Fault::Name)?;
        let dark = file.get("appearance").and_then(appearance).ok_or(Fault::Appearance)?;
        let colors = file.get("colors").and_then(Value::as_object).ok_or(Fault::NoColors)?;
        let key = match file.get("id") {
            None => key(&name),
            Some(it) => it.as_str().filter(|it| is_key(it)).ok_or(Fault::Key)?.to_owned(),
        };
        if is_taken(&key) {
            return Err(Fault::Reserved(key));
        }
        let seed = |name: &str| match file.get(name) {
            None => Ok(None),
            Some(it) => tone(it).map(Some).ok_or_else(|| Fault::Color(name.to_owned())),
        };
        // A file may name just the two colours the others follow from.
        let base = match (seed("canvas")?, seed("accent")?) {
            (Some(canvas), Some(accent)) => Colors::vivid(dark, canvas.rgb, accent.rgb),
            _ => *Named::Crucible.colors(dark),
        };
        let mut halves = Both { dark: None, light: None };
        *halves.of_mut(dark) = Some(over(base, colors, strict)?);
        if let Some(variants) = file.get("variants") {
            for (name, colors) in variants.as_object().ok_or(Fault::Variants)? {
                let of = appearance(&Value::String(name.clone())).ok_or(Fault::Variants)?;
                if of == dark {
                    if strict {
                        return Err(Fault::Variants);
                    }
                    continue;
                }
                let colors = colors.as_object().ok_or(Fault::NoColors)?;
                *halves.of_mut(of) = Some(over(*Named::Crucible.colors(of), colors, strict)?);
            }
        }
        let collection = match file.get("collection") {
            None => None,
            Some(it) => match Collection::deserialize(it).ok().and_then(Collection::checked) {
                None if strict => return Err(Fault::Collection),
                it => it,
            },
        };
        let managed = file.get("managed") == Some(&Value::Bool(true));
        Ok(Self { key, name, dark, halves, collection, managed })
    }

    pub fn written(&self) -> Written<'_> {
        let name = |dark| if dark { "dark" } else { "light" };
        let other = self.half(!self.dark).map(|it| [(name(!self.dark), it)].into());
        Written {
            version: VERSION,
            id: &self.key,
            name: &self.name,
            appearance: name(self.dark),
            colors: self.half(self.dark).unwrap_or(Named::Crucible.colors(self.dark)),
            variants: other,
            collection: self.collection.as_ref(),
            managed: self.managed.then_some(true),
        }
    }

    /// The same under another name, if it may have that.
    pub fn renamed(&self, name: &str) -> Option<Self> {
        let name = label(name)?;
        let key = key(&name);
        (!is_taken(&key)).then(|| Self { key, name, collection: None, ..self.clone() })
    }

    /// As a file for somebody else.
    pub fn file(&self) -> serde_json::Result<String> {
        Ok(serde_json::to_string_pretty(&self.written())? + "\n")
    }
}

#[derive(Serialize)]
pub struct Written<'a> {
    version: u64,
    id: &'a str,
    name: &'a str,
    appearance: &'static str,
    colors: &'a Colors,
    #[serde(skip_serializing_if = "Option::is_none")]
    variants: Option<std::collections::BTreeMap<&'static str, &'a Colors>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    collection: Option<&'a Collection>,
    #[serde(skip_serializing_if = "Option::is_none")]
    managed: Option<bool>,
}

impl Collection {
    fn checked(self) -> Option<Self> {
        let fits = |it: char| it.is_ascii_alphanumeric() || ".:-".contains(it);
        let id = self.id.len() <= 128 && self.id.starts_with(|it: char| it.is_ascii_alphanumeric());
        (id && self.id.chars().all(fits)).then_some(())?;
        Some(Self { label: label(&self.label)?, id: self.id })
    }
}

/// A file of before there was a colour for every role.
fn eight(file: &Map<String, Value>) -> Result<Theme, Fault> {
    let half = |name: &str| -> Result<Eight, Fault> {
        let colors = file.get(name).ok_or(Fault::NoColors)?;
        Eight::deserialize(colors).map_err(|_| Fault::Color(name.to_owned()))
    };
    let (dark, light) = (half("dark")?, half("light")?);
    // Its name could be empty.
    let name = file.get("name").and_then(Value::as_str).and_then(label).unwrap_or_default();
    let halves = Both { dark: Some(dark.colors(true)), light: Some(light.colors(false)) };
    Ok(Theme { key: key(&name), name, dark: true, halves, collection: None, managed: false })
}

/// `base` with the colours a file names.
fn over(mut base: Colors, named: &Map<String, Value>, strict: bool) -> Result<Colors, Fault> {
    if named.is_empty() && strict {
        return Err(Fault::Empty);
    }
    for (name, color) in named {
        match (Role::by_name(name), tone(color)) {
            (Some(role), Some(tone)) => base.set(role, tone),
            _ if !strict => {}
            (None, _) => return Err(Fault::Role(name.clone())),
            (_, None) => return Err(Fault::Color(name.clone())),
        }
    }
    Ok(base)
}

fn tone(value: &Value) -> Option<Tone> {
    value.as_str()?.parse().ok()
}

fn appearance(value: &Value) -> Option<bool> {
    match value.as_str()? {
        "dark" => Some(true),
        "light" => Some(false),
        _ => None,
    }
}

fn bytes(count: u64, texts: &Texts) -> String {
    match count.div_ceil(1024) {
        it @ ..1000 => format!("{it} KB"),
        _ => storage::bytes(count, texts),
    }
}

/// A name without the space around it, if there is one and it is not too long.
pub fn label(name: &str) -> Option<String> {
    let name: String = name.trim().chars().filter(|it| !it.is_control()).collect();
    (!name.is_empty() && name.chars().count() <= NAME).then_some(name)
}

fn is_key(key: &str) -> bool {
    let fits = |it: u8| it.is_ascii_lowercase() || it.is_ascii_digit() || it == b'-';
    (1..=48).contains(&key.len()) && !key.starts_with('-') && key.bytes().all(fits)
}

/// Whether no theme of the user's may have this key.
pub fn is_taken(key: &str) -> bool {
    TAKEN.contains(&key)
}

/// The key a theme of this name gets.
pub fn key(name: &str) -> String {
    let name = name.trim().to_lowercase();
    let mut key = String::new();
    for letter in name.chars() {
        if letter.is_ascii_alphanumeric() {
            key.push(letter);
        } else if !key.is_empty() && !key.ends_with('-') {
            key.push('-');
        }
    }
    let key = key.trim_end_matches('-');
    let key: String = key.chars().take(NAME).collect();
    if !key.is_empty() {
        return key;
    }
    if name.is_empty() {
        return "custom-theme".into();
    }
    // A name without a letter that fits still has a key of its own, the same every time.
    let hash = name
        .encode_utf16()
        .fold(2_166_136_261_u32, |hash, it| (hash ^ u32::from(it)).wrapping_mul(16_777_619));
    format!("theme-{}", base36(hash))
}

fn base36(mut number: u32) -> String {
    let mut digits = Vec::new();
    loop {
        digits.push(char::from_digit(number % 36, 36).unwrap_or('0'));
        number /= 36;
        if number == 0 {
            return digits.into_iter().rev().collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = r##"{"version": 1, "name": "Moos",
        "dark": {"frame": "#21362b", "card": "#1b2821", "text": "#fffaff", "muted": "#a7a9aa",
            "frame_muted": "#bdbdbf", "line": "#415f4f", "primary": "#69d69a", "on_primary": "#241523"},
        "light": {"frame": "#e2ede7", "card": "#f3f7f4", "text": "#241523", "muted": "#70686f",
            "frame_muted": "#5c525b", "line": "#cbd5d1", "primary": "#1b7d50", "on_primary": "#fffaff"}}"##;

    fn code(theme: &Theme, dark: bool, role: Role) -> String {
        theme.half(dark).expect("this version").get(role).to_string()
    }

    #[test]
    fn a_file_of_eight_colours_is_still_read() {
        let theme = Theme::read(OLD).expect("a theme");
        assert_eq!((theme.name.as_str(), theme.key.as_str()), ("Moos", "moos"));
        assert!(theme.half(true).is_some() && theme.half(false).is_some());
        assert_eq!(code(&theme, true, Role::Sidebar), "#21362b");
        assert_eq!(code(&theme, false, Role::Canvas), "#f3f7f4");
        assert_eq!(Theme::read(&OLD.replace("#21362b", "green")), Err(Fault::Color("dark".into())));
        // What it becomes is written the new way and read again as the same.
        assert_eq!(Theme::read(&theme.file().expect("a file")), Ok(theme));
    }

    #[test]
    fn a_theme_made_elsewhere_is_read() {
        let file = r##"{"version": 1, "id": "dusk-2", "name": " Dusk ", "appearance": "dark",
            "colors": {"canvas": "oklch(0.2 0.02 280)", "border": "rgb(255 255 255 / 10%)"},
            "variants": {"light": {"canvas": "#fafafa"}},
            "collection": {"id": "open-vsx:some.dusk", "label": "Dusk"}, "managed": true}"##;
        let theme = Theme::read(file).expect("a theme");
        assert_eq!((theme.key.as_str(), theme.name.as_str(), theme.dark), ("dusk-2", "Dusk", true));
        assert_eq!(code(&theme, true, Role::Border), "#ffffff1a");
        assert_eq!(code(&theme, false, Role::Canvas), "#fafafa");
        // What it leaves open is that of the default theme.
        assert_eq!(code(&theme, true, Role::Text), Named::Crucible.colors(true).get(Role::Text).to_string());
        assert_eq!(theme.collection.as_ref().map(|it| it.label.as_str()), Some("Dusk"));
        assert!(theme.managed);
        assert_eq!(Theme::read(&theme.file().expect("a file")), Ok(theme));
    }

    #[test]
    fn two_colours_are_enough_for_a_file() {
        let file = r##"{"version": 1, "name": "Two", "appearance": "dark", "canvas": "#101418",
            "accent": "#3b82f6", "colors": {"text": "#ffffff"}}"##;
        let theme = Theme::read(file).expect("a theme");
        let tone = |it: &str| it.parse::<Tone>().expect("a colour").rgb;
        let made = Colors::vivid(true, tone("#101418"), tone("#3b82f6"));
        assert_eq!(code(&theme, true, Role::Sidebar), made.get(Role::Sidebar).to_string());
        assert_eq!((code(&theme, true, Role::Text).as_str(), theme.half(false)), ("#ffffff", None));
    }

    #[test]
    fn a_file_that_holds_no_theme_says_why() {
        let good = r##"{"version": 1, "name": "A", "appearance": "dark", "colors": {"canvas": "#000000"}}"##;
        assert!(Theme::read(good).is_ok());
        for (from, to, fault) in [
            ("}}", "}", Fault::NotJson),
            (good, "[]", Fault::NotAnObject),
            ("\"version\": 1", "\"version\": 2", Fault::Version),
            ("\"A\"", "\"  \"", Fault::Name),
            ("\"A\"", &format!("\"{}\"", "a".repeat(49)), Fault::Name),
            ("\"dark\"", "\"dim\"", Fault::Appearance),
            ("colors", "colours", Fault::NoColors),
            ("\"canvas\": \"#000000\"", "", Fault::Empty),
            ("canvas", "window", Fault::Role("window".into())),
            ("#000000", "var(--x)", Fault::Color("canvas".into())),
            ("\"name\"", "\"id\": \"A B\", \"name\"", Fault::Key),
            ("\"A\"", "\"Grove\"", Fault::Reserved("grove".into())),
            ("\"name\"", "\"variants\": {\"dark\": {}}, \"name\"", Fault::Variants),
            ("\"name\"", "\"collection\": {\"id\": \"/\", \"label\": \"x\"}, \"name\"", Fault::Collection),
        ] {
            assert_eq!(Theme::read(&good.replace(from, to)), Err(fault), "{to}");
        }
    }

    #[test]
    fn a_name_gives_a_key() {
        for (name, want) in [
            (" Night  Sky! ", "night-sky"),
            ("Ärger", "rger"),
            ("", "custom-theme"),
            ("夜", "theme-70lml7"),
            ("空", "theme-1yw5ep9"),
        ] {
            assert_eq!(key(name), want);
            assert!(is_key(want), "{want}");
        }
    }
}
