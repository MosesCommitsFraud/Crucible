//! Drawing on an image before it is sent: lines, arrows and words, all of which can be undone.

use std::sync::Arc;

use crucible_kit::{Button, Kind, Look, Segments, Size};
use crucible_theme::{Theme, font, icons, size};
use rune::el::text_spec::TextShadow;
use rune::{
    Color, Cursor, Drag, El, Key, KeyEvent, LineCap, Phase, Shape, TextEdit, TextStyle, Tx, canvas_with, col,
    el, row, text,
};
use rune_kit::TextInput;

use super::marks::{Mark, within};
use crate::app::App;
use crate::link::Given;

const WIDTH: f32 = 4.0;
const LABEL: f32 = 20.0;
/// How far the edge of words reaches, as a part of their height.
const EDGE: f32 = 1.0 / 14.0;
const FIELD: [f32; 2] = [192.0, 32.0];
const LIMIT: usize = 200;
/// What is painted for the file, and where.
const LAYER: &str = "drawn-layer";
const NAME: &str = "drawing-label";

const COLOURS: [u32; 5] = [0xef_44_44, 0xf5_9e_0b, 0x22_c5_5e, 0xff_ff_ff, 0x00_00_00];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tool {
    #[default]
    Line,
    Arrow,
    Words,
    Erase,
}

const TOOLS: [Tool; 4] = [Tool::Line, Tool::Arrow, Tool::Words, Tool::Erase];

/// Words that are being written.
struct Label {
    at: [f32; 2],
    high: f32,
    edit: TextEdit,
}

#[derive(Default)]
pub struct Drawing {
    tool: Tool,
    /// Among [`COLOURS`], or the colour of the theme.
    colour: Option<usize>,
    marks: Vec<Mark>,
    /// What was there before each step.
    before: Vec<Vec<Mark>>,
    /// Being drawn right now.
    live: Option<Mark>,
    label: Option<Label>,
    /// So many pixels of the screen are one point, as the marks are being painted.
    density: f32,
    pub saving: bool,
    pub failed: bool,
}

impl Drawing {
    /// One of each, for stills.
    pub fn begun_with_all() -> Self {
        let red = Color::srgb(COLOURS[0]);
        let wave =
            (0..40u8).map(|it| [120.0 + f32::from(it) * 6.0, 300.0 + (f32::from(it) / 4.0).sin() * 40.0]);
        let marks = vec![
            Mark::Line { points: wave.collect(), width: 5.0, color: red },
            Mark::Arrow {
                from: [700.0, 460.0],
                to: [480.0, 200.0],
                width: 5.0,
                color: Color::srgb(COLOURS[2]),
            },
            Mark::Label {
                at: [640.0, 470.0],
                size: [160.0, 36.0],
                high: 28.0,
                text: "Too narrow".into(),
                color: red,
                edge: Color::BLACK.alpha(0.6),
            },
        ];
        Self { before: vec![Vec::new()], marks, colour: Some(0), ..Self::default() }
    }

    #[cfg(test)]
    pub fn marks(&self) -> usize {
        self.marks.len()
    }

    pub fn begun(&self) -> bool {
        !self.marks.is_empty() || self.live.is_some() || self.written().is_some()
    }

    pub fn leave_label(&mut self) -> bool {
        self.label.take().is_some()
    }

    fn change(&mut self, marks: Vec<Mark>) {
        self.before.push(std::mem::replace(&mut self.marks, marks));
    }

    fn add(&mut self, mark: Mark) {
        let mut marks = self.marks.clone();
        marks.push(mark);
        self.change(marks);
    }

    fn undo(&mut self) {
        if !self.leave_label()
            && let Some(marks) = self.before.pop()
        {
            self.marks = marks;
        }
    }

    fn color(&self, theme: &Theme) -> Color {
        self.colour.map_or(theme.t.primary, |it| Color::srgb(COLOURS[it]))
    }

    fn written(&self) -> Option<(&Label, &str)> {
        let label = self.label.as_ref()?;
        Some((label, label.edit.text.trim())).filter(|it| !it.1.is_empty())
    }

    /// The words being written as they will be on an image of this size.
    fn label(&self, theme: &Theme, image: [f32; 2]) -> Option<Mark> {
        let (label, said) = self.written()?;
        let color = self.color(theme);
        // Black and the colour of the theme are dark on many images.
        let dark = matches!(self.colour, None | Some(4));
        let edge = if dark { Color::WHITE.alpha(0.85) } else { Color::BLACK.alpha(0.6) };
        let around = |high: f32| {
            let (wide, tall) = rune::text::measure(said, &[], style(high), None);
            [wide + 2.0 * high * EDGE, tall + 2.0 * high * EDGE]
        };
        let whole = around(label.high);
        let high = label.high * (image[0] / whole[0]).min(image[1] / whole[1]).min(1.0);
        let size = around(high);
        let at = [0, 1].map(|side| label.at[side].min(image[side] - size[side]).max(0.0));
        Some(Mark::Label { at, size, high, text: said.to_owned(), color, edge })
    }

    fn finish_label(&mut self, theme: &Theme, image: [f32; 2]) {
        let mark = self.label(theme, image);
        self.label = None;
        mark.into_iter().for_each(|it| self.add(it));
    }

    fn pick(&mut self, tool: Tool, theme: &Theme, image: [f32; 2]) {
        self.finish_label(theme, image);
        self.tool = tool;
    }

    /// The pointer is at `at` in the pixels of the image, of which each point shows `scale`.
    fn drag(
        &mut self,
        phase: Phase,
        at: [f32; 2],
        stopped: bool,
        scale: f32,
        theme: &Theme,
        image: [f32; 2],
    ) {
        let (width, color) = (WIDTH * scale, self.color(theme));
        match phase {
            Phase::Down => match self.tool {
                Tool::Line => self.live = Some(Mark::Line { points: vec![at], width, color }),
                Tool::Arrow => self.live = Some(Mark::Arrow { from: at, to: at, width, color }),
                Tool::Erase => {
                    if let Some(hit) = self.marks.iter().rposition(|it| it.is_at(at)) {
                        let mut marks = self.marks.clone();
                        marks.remove(hit);
                        self.change(marks);
                    }
                }
                Tool::Words => {}
            },
            Phase::Move => match &mut self.live {
                Some(Mark::Line { points, .. }) if points.last() != Some(&at) => points.push(at),
                Some(Mark::Arrow { from, to, .. }) => *to = within(*from, at, image),
                _ => {}
            },
            Phase::Up => {
                if self.tool == Tool::Words && !stopped {
                    self.finish_label(theme, image);
                    self.label = Some(Label { at, high: LABEL * scale, edit: TextEdit::default() });
                }
                let done = self.live.take().filter(|it| match it {
                    Mark::Line { points, .. } => points.len() > 1,
                    Mark::Arrow { .. } => !stopped && !it.path(1.0).is_empty(),
                    Mark::Label { .. } => false,
                });
                done.into_iter().for_each(|it| self.add(it));
            }
        }
    }
}

fn style(high: f32) -> TextStyle {
    TextStyle { size: high, ..font::UI_MEDIUM }.lh(high * 1.2)
}

fn drawing(app: &mut App) -> Option<&mut Drawing> {
    app.enlarged.as_mut()?.drawing.as_mut().filter(|it| !it.saving)
}

/// All marks on an image that is drawn `scale` as large.
fn layer(marks: Vec<Mark>, scale: f32) -> El {
    let words: Vec<_> = marks
        .iter()
        .enumerate()
        .filter_map(|(at, it)| match it {
            Mark::Label { at: place, high, text: said, color, edge, .. } => {
                let around = high * EDGE * scale;
                let ring = (0..12u8).map(|it| {
                    let (sin, cos) = (f32::from(it) * std::f32::consts::TAU / 12.0).sin_cos();
                    TextShadow::new(cos * around, sin * around, 0.0, *edge)
                });
                let words = text(said.clone()).font(style(high * scale)).color(*color).text_shadows(ring);
                let [x, y] = place.map(|it| it * scale + around);
                Some(words.key(format!("label-{at}")).absolute(x, y))
            }
            _ => None,
        })
        .collect();
    let lines = canvas_with(move |_, _| {
        marks.iter().fold(Shape::new(), |shape, it| match it {
            Mark::Line { width, color, .. } | Mark::Arrow { width, color, .. } => {
                shape.stroke_svg(&it.path(scale), width * scale, LineCap::Round, *color)
            }
            Mark::Label { .. } => shape,
        })
    });
    el().w_full()
        .h_full()
        .child(lines.key("lines").a11y_hidden().absolute(0.0, 0.0).w_full().h_full())
        .children(words)
}

/// Lies exactly over an image of `image` pixels that is `shown` large.
pub fn over(app: &App, look: &Look, image: [f32; 2], shown: [f32; 2]) -> Option<El> {
    let it = app.enlarged.as_ref()?;
    let (name, it) = (&it.image().name, it.drawing.as_ref()?);
    let scale = shown[0] / image[0];
    let written = it.label(&look.theme, image);
    let marks: Vec<_> = it.marks.iter().chain(&it.live).chain(&written).cloned().collect();
    let theme = look.theme.clone();
    let cursor = match it.tool {
        Tool::Line | Tool::Arrow => Cursor::Crosshair,
        Tool::Words => Cursor::Text,
        Tool::Erase => Cursor::Pointer,
    };
    let field = it.label.as_ref().map(|label| {
        let [x, y] = label.at.map(|it| it * scale);
        let up = label.at[1] > image[1] / 2.0;
        let top = if up { (y - FIELD[1] - 4.0).max(0.0) } else { y + 28.0 };
        let (t, theme) = (&look.theme.t, look.theme.clone());
        let said = look.texts.drawn_label;
        let edit = TextInput::new(&label.edit)
            .label(said)
            .placeholder(said)
            .width(None)
            .on_edit(|app: &mut App| {
                let label = app.enlarged.as_mut().and_then(|it| it.drawing.as_mut()?.label.as_mut());
                label.map_or(&mut app.list.search, |it| &mut it.edit)
            })
            .on_submit(move |app: &mut App, tx: &mut Tx| {
                drawing(app).into_iter().for_each(|it| it.finish_label(&theme, image));
                tx.focus("drawing-done", false);
            })
            .build(&look.theme.kit)
            .key(NAME)
            .w_full()
            .max_len(LIMIT)
            .fill(t.popover)
            .border(1.0, t.input);
        row()
            .key("label")
            .absolute(x.min(shown[0] - FIELD[0]).max(0.0), top)
            .w(FIELD[0])
            .radius(size::CONTROL_RADIUS)
            .fill(t.popover)
            .child(edit)
    });
    let ground = layer(marks, scale)
        .key("ground")
        .absolute(0.0, 0.0)
        .size(shown[0], shown[1])
        .clip_x()
        .clip_y()
        .cursor(cursor)
        .role("img")
        .label(look.texts.draw_on_named.replacen("{}", name, 1))
        .on_drag(move |app: &mut App, drag: &mut Drag, tx: &mut Tx| {
            let at = [drag.x, drag.y].map(|it| (it / scale * 10.0).round() / 10.0);
            let Some(it) = drawing(app) else { return };
            it.drag(drag.phase, at, drag.cancelled(), 1.0 / scale, &theme, image);
            tx.focus(if it.label.is_some() { NAME } else { "drawing-done" }, false);
        });
    Some(el().key("drawing").absolute(0.0, 0.0).size(shown[0], shown[1]).child(ground).children(field))
}

/// The tools, above the image.
pub fn tools(app: &App, look: &Look, image: [f32; 2]) -> Option<El> {
    let it = app.enlarged.as_ref()?.drawing.as_ref()?;
    let (t, texts) = (&look.theme.t, look.texts);
    let names = [texts.draw_line, texts.draw_arrow, texts.draw_words, texts.draw_erase];
    let chosen = TOOLS.iter().position(|tool| *tool == it.tool);
    let theme = look.theme.clone();
    let tools = Segments::new("drawing-tool", texts.drawing_tool, &names, chosen)
        .help(
            [texts.draw_line_key, texts.draw_arrow_key, texts.draw_words_key, texts.draw_erase_key]
                .map(str::to_owned)
                .to_vec(),
        )
        .signs(&[&icons::PENCIL, &icons::MOVE_UP_RIGHT, &icons::TYPE, &icons::ERASER])
        .build(look, move |app: &mut App, at, _| {
            if let Some(it) = drawing(app) {
                it.pick(TOOLS[at], &theme, image);
            }
        });
    let colours = std::iter::once(None).chain((0..COLOURS.len()).map(Some)).zip([
        texts.colour_theme,
        texts.colour_red,
        texts.colour_orange,
        texts.colour_green,
        texts.colour_white,
        texts.colour_black,
    ]);
    let colours = colours.map(|(colour, name)| {
        let ink = colour.map_or(t.primary, |it| Color::srgb(COLOURS[it]));
        let chosen = it.colour == colour;
        let dot = el().size(16.0, 16.0).radius(8.0).fill(ink).border(1.0, t.foreground.alpha(0.2));
        row()
            .key(name)
            .size(28.0, 28.0)
            .center()
            .radius(6.0)
            .fill(if chosen { look.theme.calm.held } else { Color::TRANSPARENT })
            .hover_fill(look.theme.calm.rest)
            .cursor(Cursor::Pointer)
            .focusable(true)
            .role("radio")
            .checked(chosen)
            .label(name)
            .help(name)
            .child(dot)
            .on_press(move |app: &mut App| {
                if let Some(it) = drawing(app) {
                    it.colour = colour;
                    if it.tool == Tool::Erase {
                        it.tool = Tool::Line;
                    }
                }
            })
    });
    let undo = Button::new(texts.undo).glyph(&icons::UNDO_2).kind(Kind::Ghost).size(Size::Sm);
    let undo = undo.enabled(!it.saving && (it.label.is_some() || !it.before.is_empty()));
    let undo = undo.build(look, |app: &mut App| drawing(app).into_iter().for_each(Drawing::undo));
    let theme = look.theme.clone();
    let done = Button::new(texts.status_done).kind(Kind::Main).size(Size::Sm).enabled(!it.saving);
    let done = done.build(look, move |app: &mut App, tx: &mut Tx| finish(app, &theme, image, tx));
    let failed = it.failed.then(|| {
        text(texts.drawing_failed)
            .key("failed")
            .role("alert")
            .font(font::SMALL)
            .color(t.destructive)
            .px(8.0)
            .pb(4.0)
    });
    let line = row()
        .key("line")
        .gap(4.0)
        .center_y()
        .child(tools)
        .child(row().key("colours").role("radiogroup").label(texts.stroke_colour).px(4.0).children(colours))
        .child(undo.key("undo"))
        .child(done.key("drawing-done"));
    let bar = col()
        .key("tools")
        .gap(4.0)
        .padding(4.0)
        .items_center()
        .radius(size::CONTROL_RADIUS)
        .border(1.0, t.border)
        .fill(t.popover)
        .child(line)
        .children(failed);
    Some(bar)
}

/// The keys while drawing. Those of the field for words come first.
pub fn key(app: &mut App, key: &KeyEvent, theme: &Theme, image: [f32; 2], tx: &mut Tx) -> bool {
    let Some(it) = drawing(app) else { return false };
    let (mods, plain) = (key.mods, key.mods == rune::Mods::default());
    let Key::Text(said) = &key.key else {
        let done = key.key == Key::Enter && plain;
        if done {
            finish(app, theme, image, tx);
        }
        return done;
    };
    if (mods.ctrl || mods.cmd) && !mods.shift && !mods.alt && said.eq_ignore_ascii_case("z") {
        it.undo();
        return true;
    }
    let tool = match said.to_lowercase().as_str() {
        "d" => Tool::Line,
        "a" => Tool::Arrow,
        "t" => Tool::Words,
        "e" => Tool::Erase,
        _ => return false,
    };
    if plain && it.label.is_none() {
        it.pick(tool, theme, image);
    }
    plain && it.label.is_none()
}

/// The marks are painted once in the size of the file, where nobody sees it.
pub fn painted(app: &App, image: [f32; 2]) -> Option<El> {
    let it = app.enlarged.as_ref()?.drawing.as_ref().filter(|it| it.saving)?;
    let density = it.density;
    let whole =
        layer(it.marks.clone(), 1.0 / density).key(LAYER).size(image[0] / density, image[1] / density);
    Some(el().key("painting").absolute(0.0, 0.0).size(1.0, 1.0).clip_x().clip_y().a11y_hidden().child(whole))
}

fn finish(app: &mut App, theme: &Theme, image: [f32; 2], tx: &mut Tx) {
    let Some(it) = drawing(app) else { return };
    it.finish_label(theme, image);
    if it.marks.is_empty() {
        return app.enlarged.iter_mut().for_each(|it| it.drawing = None);
    }
    (it.saving, it.failed, it.density) = (true, false, tx.scale().max(1.0));
    tx.capture_subtree(LAYER, |app: &mut App, painted, _| {
        let Some(it) = app.enlarged.as_mut() else { return };
        let image = it.image().clone();
        let layer = painted.ok().and_then(|it| it.to_rgba());
        match (layer, &app.link) {
            (Some((wide, high, rgba)), Some(link)) => {
                let layer = (wide, high, Arc::from(rgba));
                let whole = !app.settings.fits_images;
                link.attach(app.attach_as(), Given::Drawn { over: image, layer }, None, whole);
            }
            _ => {
                if let Some(it) = &mut it.drawing {
                    (it.saving, it.failed) = (false, true);
                }
            }
        }
    });
}
