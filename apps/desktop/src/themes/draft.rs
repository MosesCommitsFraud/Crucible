//! A theme while it is made or changed. The window is drawn with it, and nothing is kept before it is saved.

use crucible_kit::Texts;
use crucible_theme::{Both, Colors, Named, Rgb, Role, Tokens, Tone};
use rune::TextEdit;
use rune_kit::Hsv;

use super::file::{self, Fault, Theme};
use super::inspect::Inspect;
use super::{Choice, Own, Themes};
use crate::app::App;

/// The two colours that all others can follow from.
pub const TWO: [Role; 2] = [Role::Canvas, Role::Accent];

pub struct Draft {
    /// The one that is changed. A new one has no number yet.
    pub(super) of: Option<u32>,
    pub name: TextEdit,
    /// Which version is worked on and seen.
    pub dark: bool,
    pub colors: Both<Colors>,
    /// Every colour is shown, not just the two.
    pub advanced: bool,
    /// Some were set by themselves, so that not all follow from the two.
    apart: bool,
    pub filter: TextEdit,
    pub refused: Option<String>,
    /// The colour the user was at last.
    pub at: Option<Role>,
    pub mixing: Option<Mixing>,
    /// What is being typed for a colour, which need not be one yet.
    pub typed: Option<(Role, TextEdit)>,
    pub place: Place,
    /// The keyboard is in the editor.
    pub focused: bool,
    pub inspect: Inspect,
}

/// The picker that is open.
pub struct Mixing {
    pub role: Role,
    /// Keeps the hue while the colour is grey.
    pub hsv: Hsv,
    pub hex: TextEdit,
    pub rgb: TextEdit,
    /// What Escape goes back to.
    before: (Both<Colors>, bool),
}

/// Where the editor is, once the user has moved it or made it larger.
#[derive(Clone, Copy, Default)]
pub struct Place {
    pub at: Option<(f32, f32)>,
    pub size: Option<(f32, f32)>,
    /// Only its head is shown.
    pub small: bool,
    /// Where it was drawn last: left, top, width and height.
    pub drawn: [f32; 4],
    /// The same when the user took hold of it.
    pub held: [f32; 4],
}

impl Draft {
    fn new(of: Option<u32>, name: String, dark: bool, colors: Both<Colors>, managed: bool) -> Self {
        Self {
            of,
            name: TextEdit::new(name),
            dark,
            colors,
            // Where the two colours no longer say everything, the others are not to be lost.
            advanced: !managed,
            apart: !managed,
            filter: TextEdit::default(),
            refused: None,
            at: None,
            mixing: None,
            typed: None,
            place: Place::default(),
            focused: false,
            inspect: Inspect::default(),
        }
    }

    pub fn is_new(&self) -> bool {
        self.of.is_none()
    }

    pub fn color(&self, role: Role) -> Tone {
        self.colors.of(self.dark).get(role)
    }

    /// Sets a colour with those that follow from it.
    fn set(&mut self, role: Role, tone: Tone) {
        let colors = self.colors.of_mut(self.dark);
        if self.advanced {
            *colors = colors.with_family(role, tone);
            self.apart = true;
        } else {
            colors.set(role, tone);
            *colors = follow(colors, self.dark);
        }
    }

    /// Sets the colour of the picker. Where it is one of the two it may become another one, so that it can be told
    /// from the background. The picker goes along.
    fn mix(&mut self, hsv: Hsv) {
        let (Some(role), Ok(color)) = (self.mixing.as_ref().map(|it| it.role), hsv.hex().parse()) else {
            return;
        };
        self.set(role, Tone { rgb: color, ..self.color(role) });
        let now = self.color(role).rgb;
        let Some(mixing) = &mut self.mixing else { return };
        mixing.hsv = match Hsv::from_hex(&now.to_string()) {
            Some(it) if now != color => it.keep_hue(hsv),
            _ => hsv,
        };
    }

    /// The fields of the picker say what the colour is.
    fn settle_mixing(&mut self) {
        let Some(mixing) = &mut self.mixing else { return };
        let Ok(color) = mixing.hsv.hex().parse::<Rgb>() else { return };
        (mixing.hex, mixing.rgb) = (TextEdit::new(color.to_string()), TextEdit::new(numbers(color)));
    }

    /// Shows every colour, or only two. Then the others follow from these again.
    pub fn show_all(&mut self, all: bool, own: &[Own]) {
        self.advanced = all;
        if all {
            return;
        }
        self.at = self.at.filter(|it| TWO.contains(it));
        if !std::mem::take(&mut self.apart) {
            return;
        }
        for dark in [false, true] {
            if dark == self.dark || self.changed(own).is_some_and(|it| it.theme.halves.of(dark).is_some()) {
                *self.colors.of_mut(dark) = follow(self.colors.of(dark), dark);
            }
        }
    }

    /// The theme it changes.
    fn changed<'a>(&self, own: &'a [Own]) -> Option<&'a Own> {
        own.iter().find(|it| Some(it.id) == self.of)
    }

    /// Another theme with this name, which it becomes a part of.
    pub fn joins<'a>(&self, own: &'a [Own]) -> Option<&'a Own> {
        let name = self.name.text.trim().to_lowercase();
        if name.is_empty() {
            return None;
        }
        let key = file::key(&name);
        let same = |it: &&Own| it.theme.key == key || it.theme.name.to_lowercase() == name;
        own.iter().filter(|it| Some(it.id) != self.of).find(same)
    }

    /// Why this version cannot be worked on.
    pub fn closed(&self, dark: bool, own: &[Own], texts: &Texts) -> Option<String> {
        let (said, theme) = match self.changed(own) {
            Some(it) if it.theme.half(dark).is_none() => {
                (if dark { texts.has_no_dark } else { texts.has_no_light }, it)
            }
            Some(_) => return None,
            None => {
                let it = self.joins(own).filter(|it| it.theme.half(dark).is_some())?;
                (if dark { texts.has_dark } else { texts.has_light }, it)
            }
        };
        Some(said.replace("{}", &theme.theme.name))
    }

    /// The name is another one. What is missing in the theme it belongs to now is worked on.
    fn renamed(&mut self, before: Option<u32>, own: &[Own]) {
        self.refused = None;
        let Some(it) = self.joins(own).filter(|it| self.is_new() && Some(it.id) != before) else { return };
        if it.theme.half(self.dark).is_some() && it.theme.half(!self.dark).is_none() {
            self.dark = !self.dark;
        }
    }
}

/// All colours from the two.
fn follow(colors: &Colors, dark: bool) -> Colors {
    let [canvas, accent] = TWO.map(|it| colors.get(it).rgb);
    Colors::vivid(dark, canvas, accent)
}

/// Three numbers up to 255, as a style sheet has them or without their name.
fn rgb(said: &str) -> Option<Rgb> {
    let said = said.trim().to_lowercase();
    let numbers = said.strip_prefix("rgb(").unwrap_or(&said).trim_end_matches(')');
    let numbers = numbers.split([',', ' ']).filter(|it| !it.is_empty());
    let numbers: Vec<u8> = numbers.map(|it| it.parse().ok()).collect::<Option<_>>()?;
    let [red, green, blue] = numbers[..] else { return None };
    Some([red, green, blue].into())
}

fn numbers(it: Rgb) -> String {
    it.bytes().map(|it| it.to_string()).join(", ")
}

/// Three or four digits. Most of the time that is a longer one on its way.
fn is_short(said: &str) -> bool {
    said.trim().len() <= 5
}

impl Themes {
    fn draft(&mut self) -> Option<&mut Draft> {
        self.draft.as_mut()
    }
}

impl App {
    /// What the window is drawn with, and whether that is dark.
    pub fn seen(&self, system_dark: bool) -> (Tokens, bool) {
        match &self.themes.draft {
            Some(it) => (Tokens::of(it.colors.of(it.dark), it.dark), it.dark),
            None => {
                let dark = self.settings.dark(system_dark);
                (self.tokens(dark), dark)
            }
        }
    }

    /// A new theme begins as the one in use. `dark` is the version that is seen.
    pub fn new_theme(&mut self, dark: bool) {
        self.begin_theme(self.theme_of(dark), String::new(), dark);
    }

    /// Changes the theme in use, or begins a new one where that is not the user's own.
    pub fn toggle_theme_editor(&mut self) {
        let dark = self.dark.get();
        match self.theme_of(dark) {
            _ if self.themes.draft.is_some() => self.close_draft(),
            Choice::Own(id) => self.edit_theme(id, dark),
            Choice::Named(_) => self.new_theme(dark),
        }
    }

    pub fn copy_theme(&mut self, choice: Choice, dark: bool, texts: &Texts) {
        let name = texts.copy_of.replace("{}", &self.themes.name(choice, texts));
        self.begin_theme(choice, name, dark);
    }

    fn begin_theme(&mut self, from: Choice, name: String, dark: bool) {
        // The first theme has no colours that the two would lose.
        let managed = match from {
            Choice::Named(it) => it == Named::default(),
            Choice::Own(id) => self.themes.find(id).is_some_and(|it| it.theme.managed),
        };
        self.open_draft(None, from, name, dark, managed);
    }

    pub fn edit_theme(&mut self, id: u32, dark: bool) {
        let Some(own) = self.themes.find(id) else { return };
        let (name, managed) = (own.theme.name.clone(), own.theme.managed);
        self.open_draft(Some(id), Choice::Own(id), name, dark, managed);
    }

    fn open_draft(&mut self, of: Option<u32>, from: Choice, name: String, dark: bool, managed: bool) {
        // One that lacks this version shows the other.
        let dark = if self.themes.half(from, dark).is_some() { dark } else { !dark };
        let half = |dark| *self.themes.half(from, dark).unwrap_or(Named::default().colors(dark));
        let colors = Both { dark: half(true), light: half(false) };
        self.themes.draft = Some(Draft::new(of, name, dark, colors, managed));
    }

    pub fn close_draft(&mut self) {
        self.themes.draft = None;
    }

    pub fn show_draft(&mut self, dark: bool, texts: &Texts) {
        let Some(it) = &mut self.themes.draft else { return };
        if it.closed(dark, &self.themes.own, texts).is_none() {
            (it.dark, it.mixing, it.typed) = (dark, None, None);
        }
    }

    pub fn advance_draft(&mut self, all: bool) {
        if let Some(it) = &mut self.themes.draft {
            it.show_all(all, &self.themes.own);
        }
    }

    /// After the user has typed in the name. `before` is the theme it would have become a part of.
    pub fn name_draft(&mut self, before: Option<u32>) {
        if let Some(it) = &mut self.themes.draft {
            it.renamed(before, &self.themes.own);
        }
    }

    /// Opens the picker of a colour, or closes it.
    pub fn mix(&mut self, role: Role) {
        let Some(it) = self.themes.draft() else { return };
        it.at = Some(role);
        if it.mixing.take().is_some_and(|it| it.role == role) {
            return;
        }
        let color = it.color(role).rgb;
        it.mixing = Some(Mixing {
            role,
            hsv: Hsv::from_hex(&color.to_string()).unwrap_or(Hsv::new(0.0, 0.0, 0.0)),
            hex: TextEdit::new(color.to_string()),
            rgb: TextEdit::new(numbers(color)),
            before: (it.colors, it.apart),
        });
    }

    pub fn stop_mixing(&mut self) {
        if let Some(it) = self.themes.draft() {
            it.mixing = None;
        }
    }

    /// Everything is as it was before the picker was open.
    pub fn undo_mixing(&mut self) {
        let Some(it) = self.themes.draft() else { return };
        if let Some(mixing) = it.mixing.take() {
            (it.colors, it.apart) = mixing.before;
        }
    }

    pub fn mixed(&mut self, hsv: Hsv) {
        if let Some(it) = self.themes.draft() {
            it.mix(hsv);
            it.settle_mixing();
        }
    }

    /// Takes what stands in one of the two fields of the picker, once it is a colour.
    pub fn mixed_words(&mut self, as_hex: bool) {
        let Some(it) = self.themes.draft() else { return };
        let Some(mixing) = &mut it.mixing else { return };
        let color = if as_hex {
            let said = mixing.hex.text.trim();
            (said.len() == 7).then(|| said.parse::<Rgb>().ok()).flatten()
        } else {
            rgb(&mixing.rgb.text)
        };
        let Some((color, hsv)) = color.and_then(|it| Some((it, Hsv::from_hex(&it.to_string())?))) else {
            return;
        };
        // The other field follows, and this one stays as it is typed.
        if as_hex {
            mixing.rgb = TextEdit::new(numbers(color));
        } else {
            mixing.hex = TextEdit::new(color.to_string());
        }
        it.mix(hsv);
    }

    /// After the user has left a field of the picker.
    pub fn settle_mixing(&mut self) {
        if let Some(it) = self.themes.draft() {
            it.settle_mixing();
        }
    }

    /// The field beside a colour. It holds what is typed until the user leaves it.
    pub fn typed_color(&mut self, role: Role) -> &mut TextEdit {
        let Some(it) = &mut self.themes.draft else { return &mut self.page_search };
        if it.typed.as_ref().is_none_or(|it| it.0 != role) {
            it.typed = Some((role, TextEdit::new(it.color(role).to_string())));
        }
        it.at = Some(role);
        &mut it.typed.get_or_insert_with(|| (role, TextEdit::default())).1
    }

    /// Takes a colour that was typed. `done` when the user leaves the field.
    pub fn take_color(&mut self, role: Role, done: bool) {
        let Some(it) = self.themes.draft() else { return };
        let Some((_, said)) = it.typed.as_ref().filter(|it| it.0 == role) else { return };
        let tone = said.text.trim().parse::<Tone>().ok().filter(|_| is_short(&said.text) == done);
        if let Some(tone) = tone {
            it.set(role, tone);
        }
        if done {
            it.typed = None;
        }
    }

    pub fn save_draft(&mut self, texts: &Texts) {
        let Some(mut draft) = self.themes.draft.take() else { return };
        match self.kept_draft(&draft) {
            Ok(()) => {}
            Err(refused) => {
                draft.refused = Some(refused.said(texts));
                self.themes.draft = Some(draft);
            }
        }
    }

    fn kept_draft(&mut self, draft: &Draft) -> Result<(), Refused> {
        let name = file::label(&draft.name.text).ok_or(Refused::Name)?;
        let themes = &mut self.themes;
        let joined = draft.joins(&themes.own).map(|it| it.id);
        let halves = match draft.changed(&themes.own) {
            Some(it) => [false, true].into_iter().filter(|dark| it.theme.half(*dark).is_some()).collect(),
            None => vec![draft.dark],
        };
        let Some(joined) = joined else {
            let colors = |dark| halves.contains(&dark).then(|| *draft.colors.of(dark));
            let halves = Both { dark: colors(true), light: colors(false) };
            if let Some(own) = draft.of.and_then(|it| themes.find_mut(it)) {
                own.theme = Theme { name, halves, managed: !draft.advanced, ..own.theme.clone() };
                return Ok(());
            }
            let key = file::key(&name);
            if file::is_taken(&key) {
                return Err(Refused::Taken(key));
            }
            let theme =
                Theme { key, name, dark: draft.dark, halves, collection: None, managed: !draft.advanced };
            let id = themes.add(None, theme);
            self.choose_theme(Choice::Own(id));
            return Ok(());
        };
        let Some(own) = themes.find_mut(joined) else { return Ok(()) };
        if let Some(dark) = halves.iter().find(|it| own.theme.half(**it).is_some()) {
            let both = own.theme.half(!*dark).is_some();
            return Err(Refused::Half(own.theme.name.clone(), (!both).then_some(*dark)));
        }
        for dark in halves {
            *own.theme.halves.of_mut(dark) = Some(*draft.colors.of(dark));
        }
        own.theme.managed &= !draft.advanced;
        // The one that was changed is a part of the other now.
        themes.own.retain(|it| Some(it.id) != draft.of);
        self.choose_theme(Choice::Own(joined));
        Ok(())
    }
}

/// Why a theme cannot be saved like this.
enum Refused {
    Name,
    Taken(String),
    /// The other theme of this name has this version already, or both.
    Half(String, Option<bool>),
}

impl Refused {
    fn said(self, texts: &Texts) -> String {
        match self {
            Self::Name => texts.name_theme_first.into(),
            Self::Taken(key) => Fault::Reserved(key).said(texts),
            Self::Half(name, half) => {
                let said = match half {
                    Some(true) => texts.has_dark,
                    Some(false) => texts.has_light,
                    None => texts.has_both,
                };
                texts.pick_other_name.replace("{}", &said.replace("{}", &name))
            }
        }
    }
}
