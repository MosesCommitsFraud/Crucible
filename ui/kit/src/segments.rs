//! A few choices side by side, each as wide as its words.

use crucible_theme::font;
use rune::{Color, Cursor, El, Icon, Key, KeyEvent, Shadow, Tx, icon, row, text};

use crate::Look;

const HEIGHT: f32 = 28.0;

pub struct Segments<'a> {
    key: &'a str,
    label: &'a str,
    names: &'a [&'a str],
    chosen: Option<usize>,
    help: Vec<String>,
    signs: &'a [&'static Icon],
    quiet: bool,
}

impl<'a> Segments<'a> {
    pub fn new(key: &'a str, label: &'a str, names: &'a [&'a str], chosen: Option<usize>) -> Self {
        Self { key, label, names, chosen, help: Vec::new(), signs: &[], quiet: false }
    }

    /// What each says while the pointer rests on it.
    pub fn help(mut self, help: Vec<String>) -> Self {
        self.help = help;
        self
    }

    /// A picture for each in place of its name, which is said while the pointer rests on it.
    pub fn signs(mut self, signs: &'a [&'static Icon]) -> Self {
        self.signs = signs;
        self.help = self.names.iter().map(|it| (*it).to_owned()).collect();
        self
    }

    /// Without a groove and in smaller letters, for the parts of a page.
    pub fn quiet(mut self) -> Self {
        self.quiet = true;
        self
    }

    pub fn build<S: 'static>(
        self,
        look: &Look,
        pick: impl Fn(&mut S, usize, &mut Tx) + Clone + 'static,
    ) -> El {
        let (t, paint) = (&look.theme.t, look.theme.segmented());
        let (count, quiet) = (self.names.len(), self.quiet);
        let of = |at: usize| format!("{}-{at}", self.key);
        let choices = self.names.iter().enumerate().map(|(at, name)| {
            let chosen = self.chosen == Some(at);
            let press = pick.clone();
            // The arrows choose at once, as among the choices of a form.
            let (step, key) = (pick.clone(), self.key.to_owned());
            let ink = if chosen { paint.active_ink } else { paint.inactive_ink };
            let face = match self.signs.get(at) {
                Some(sign) => icon(sign, 14.0).color(ink.alpha(0.8 * ink.a)).a11y_hidden(),
                None => {
                    let font = if quiet { font::SMALL_MEDIUM } else { font::LINE_MEDIUM };
                    text((*name).to_owned()).font(font).color(ink)
                }
            };
            let it = row()
                .key(of(at))
                .h(HEIGHT - 4.0)
                .px(match (quiet, self.signs.is_empty()) {
                    (true, _) => 10.0,
                    (false, true) => 11.0,
                    (false, false) => 9.0,
                })
                .center()
                .radius(6.0)
                .cursor(Cursor::Pointer)
                .role("radio")
                .label((*name).to_owned())
                .a11y_selected(chosen)
                .focusable(true)
                .focus_ring(2.0, -2.0, look.focus)
                .hover_group()
                .child(face.group_color(t.foreground))
                .on_key(move |app: &mut S, key_: &KeyEvent, tx: &mut Tx| {
                    let to = match key_.key {
                        Key::Left | Key::Up => (at + count - 1) % count,
                        Key::Right | Key::Down => (at + 1) % count,
                        _ => return false,
                    };
                    step(app, to, tx);
                    tx.focus(format!("{key}-{to}"), true);
                    true
                })
                .on_press(move |app: &mut S, tx: &mut Tx| press(app, at, tx));
            let it = match self.help.get(at) {
                Some(help) => it.help(help.clone()),
                None => it,
            };
            if quiet {
                let veil = |share: f32| t.foreground.alpha(t.foreground.a * share);
                if chosen { it.fill(veil(0.07)) } else { it.hover(veil(0.04)) }
            } else if chosen {
                let shadow =
                    Shadow { y: 1.0, blur: 2.0, color: Color::BLACK.alpha(0.1), ..Shadow::default() };
                it.fill(paint.indicator_fill).box_shadow(shadow)
            } else {
                it.hover(if look.theme.dark {
                    t.input.alpha(t.input.a * 0.32)
                } else {
                    t.background.alpha(0.55)
                })
            }
        });
        let active = of(self.chosen.unwrap_or(0));
        let place = row().key(self.key.to_owned()).gap(2.0);
        let place = if quiet {
            place.h(HEIGHT - 4.0)
        } else {
            place.h(HEIGHT).padding(2.0).radius(8.0).fill(paint.track_fill)
        };
        place
            .role("radiogroup")
            .label(self.label.to_owned())
            .focus_group()
            .focus_group_active(active)
            .children(choices.collect::<Vec<_>>())
    }
}
