//! How a message looks while it is written. The text stays as it was typed: marks are hidden or drawn in another way.

use std::ops::Range;

use crucible_kit::Look;
use crucible_theme::{icons, size};
use rune::{Color, Cursor, El, LineFill, LineLayout, Span, TextEdit, col, el, icon, row};
use rune_kit::syntax::Highlighter;

use super::inline::{pieces, regions};
use super::keys;
use super::lines::{Kind, Line, Sign, language, lines};
use crate::app::App;

/// Around lists, quotes and code, and around headings.
const GAP: f32 = 10.4;
const ABOVE_HEADING: f32 = 20.0;
const BELOW_HEADING: f32 = 8.0;
/// How far the words of an item stand from its list, and those of a task.
const ITEM: f32 = 20.0;
const TASK: f32 = 23.2;
const TASK_DEEPER: f32 = 22.0;
const QUOTE: f32 = 14.8;
const CODE_PAD: f32 = 13.0;
/// More room below the language of a block than its line has, and below its last line.
const CODE_ABOVE: f32 = 3.3;
const CODE_BELOW: f32 = 6.4;
/// How wide a digit is, in parts of the size of the text.
const DIGIT: f32 = 0.63;
const NUMBER_GAP: f32 = 4.5;
/// A quarter as wide as the text is high.
const SPACE: &str = "\u{2005}";
const BOX: f32 = 15.2;
const PRESSED: f32 = 24.0;
/// What is drawn over a line takes no room below it.
const NONE: f32 = 0.01;

#[derive(Default)]
pub struct Shown {
    pub hidden: Vec<Range<usize>>,
    /// Other words for what is drawn in place of marks.
    pub replaced: Vec<(Range<usize>, String)>,
    pub spans: Vec<Span>,
    pub strikes: Vec<(usize, usize, Option<Color>)>,
    pub layouts: Vec<LineLayout>,
    pub fills: Vec<LineFill>,
    /// What stands below the line at a place, and how high.
    pub drawn: Vec<(usize, f32, El)>,
    /// Room above the first line and below the last.
    pub around: [f32; 2],
}

/// `header` gives what stands above the block of code at a place.
pub fn shown(edit: &TextEdit, look: &Look, mut header: impl FnMut(usize) -> El) -> Shown {
    let mut shown = Shown::default();
    let text = &edit.text;
    let lines = lines(text);
    let (from, to) = edit.range();
    let touched = |range: &Range<usize>| edit.focused && range.start <= to && from <= range.end;
    // The letters of a name are not marks.
    let mut plain = text.clone();
    for (range, _) in edit.pills() {
        plain.replace_range(range.clone(), &"x".repeat(range.len()));
    }
    let mut blocks = 0;
    for (at, line) in lines.iter().enumerate() {
        let before = at.checked_sub(1).map(|it| &lines[it]);
        let gap = before.map_or(0.0, |it| gap(it.kind, line.kind));
        if let Some(before) = before.filter(|_| gap > 0.0) {
            shown.drawn.push((before.end, gap, el().key(format!("gap-{at}"))));
        }
        let all = line.start..line.end;
        let mut layout = LineLayout::default();
        match line.kind {
            Kind::Words => {}
            Kind::Heading(level) => shown.heading(look, line, level),
            Kind::Quote => layout = beside(QUOTE),
            Kind::Item { sign, depth } => {
                let x = match sign {
                    Sign::Task(_) => TASK + TASK_DEEPER * depth as f32,
                    Sign::Number => ITEM * depth as f32 + numbers(look, text, &lines, at),
                    Sign::Bullet => ITEM * (depth + 1) as f32,
                };
                layout = beside(x);
                let sign = signed(look, text, line, sign, depth, x);
                shown.over(look, at, line, sign);
            }
            Kind::Rule if !touched(&all) => {
                let y = (look.theme.fonts.prompt.line_px() / 2.0).floor();
                shown.hidden.push(all.clone());
                let rule = el().w_full().h(1.0).fill(look.theme.t.border).absolute(0.0, y);
                shown.over(look, at, line, rule);
            }
            Kind::Rule => shown.spans.push(faint(look, all.clone())),
            Kind::Fence { opens } => {
                layout = beside(CODE_PAD);
                if touched(&all) {
                    shown.spans.push(faint(look, all.clone()).mono().size(look.theme.fonts.code.size));
                } else if opens {
                    shown.hidden.push(all.clone());
                    let button = row().pl(7.0).pt(0.6).child(header(blocks));
                    shown.over(look, at, line, button);
                    shown.drawn.push((line.end, CODE_ABOVE, el().key(format!("above-{at}"))));
                } else {
                    // Its line goes as well.
                    shown.hidden.push(line.start - 1..line.end);
                }
                if opens {
                    blocks += 1;
                    shown.code(look, text, &lines[at..]);
                }
            }
            Kind::Code => layout = beside(CODE_PAD),
        }
        if line.has_sign() && line.body > line.start {
            shown.hidden.push(line.start..line.body);
        }
        if matches!(line.kind, Kind::Words) || line.has_sign() {
            shown.marks(look, line.body, &plain[line.body..line.end], &touched);
        }
        shown.layouts.push(layout);
    }
    shown.quotes(look, &lines);
    let room = |it: &Line| if matches!(it.kind, Kind::Code | Kind::Fence { .. }) { CODE_BELOW } else { 0.0 };
    shown.around = [room(&lines[0]), room(&lines[lines.len() - 1])];
    shown
}

fn beside(x: f32) -> LineLayout {
    LineLayout { first_line_x: x, wrap_x: x, nowrap: false }
}

fn faint(look: &Look, range: Range<usize>) -> Span {
    let ink = look.theme.t.muted_foreground;
    Span::new(range.start, range.end).color(ink.alpha(ink.a * 0.75))
}

fn code(look: &Look, range: Range<usize>) -> Span {
    let ink = look.theme.t.muted_foreground;
    let size = look.theme.fonts.prompt.size * 0.92;
    Span::new(range.start, range.end).mono().size(size).bg(ink.alpha(ink.a * 0.12), 0.0)
}

/// The room between two lines. Of two that ask for some, the larger counts.
fn gap(above: Kind, below: Kind) -> f32 {
    // Tasks ask for none.
    let task = |it: Kind| matches!(it, Kind::Item { sign: Sign::Task(_), .. });
    let after = match above {
        it if task(it) => 0.0,
        Kind::Heading(_) => BELOW_HEADING,
        Kind::Item { .. } | Kind::Quote | Kind::Rule | Kind::Fence { opens: false } => GAP,
        Kind::Words | Kind::Code | Kind::Fence { opens: true } => 0.0,
    };
    let before = match below {
        it if task(it) => 0.0,
        Kind::Heading(_) => ABOVE_HEADING,
        Kind::Item { .. } | Kind::Quote | Kind::Rule => GAP,
        // Its ground reaches out above its first line.
        Kind::Fence { opens: true } => GAP + CODE_BELOW,
        Kind::Words | Kind::Code | Kind::Fence { opens: false } => 0.0,
    };
    match (above, below) {
        (_, Kind::Fence { opens: true }) => before.max(after + CODE_BELOW),
        (Kind::Item { .. }, Kind::Item { .. }) | (Kind::Quote, Kind::Quote) => 0.0,
        _ => after.max(before),
    }
}

impl Shown {
    /// Draws `what` on a line, seen from its upper left corner.
    fn over(&mut self, look: &Look, at: usize, line: &Line, what: El) {
        let high = look.theme.fonts.prompt.line_px();
        let place = col().w_full().h(high).absolute(0.0, -high).child(what);
        self.drawn.push((line.start, NONE, col().key(format!("over-{at}")).w_full().child(place)));
    }

    fn heading(&mut self, look: &Look, line: &Line, level: u8) {
        let t = &look.theme.t;
        // In parts of the size of the text around it.
        let scale = match level {
            1 => 20.0,
            2 => 18.0,
            3 => 16.0,
            _ => 14.0,
        } / 14.0;
        let ink = if level == 6 { t.muted_foreground } else { t.foreground };
        let size = look.theme.fonts.prompt.size * scale;
        self.spans.push(Span::new(line.start, line.end).weight(600.0).size(size).color(ink));
    }

    fn marks(&mut self, look: &Look, start: usize, words: &str, touched: &impl Fn(&Range<usize>) -> bool) {
        let pieces = pieces(words);
        let open: Vec<_> = regions(&pieces)
            .into_iter()
            .map(|it| it.start + start..it.end + start)
            .filter(|it| touched(it))
            .collect();
        for piece in pieces {
            let range = piece.range.start + start..piece.range.end + start;
            let Some(style) = piece.style else {
                if open.iter().any(|it| it.contains(&range.start)) {
                    self.spans.push(faint(look, range).weight(400.0));
                } else {
                    // A mark of code leaves the room that is around the code.
                    match &words[piece.range.clone()] {
                        mark if mark.starts_with('`') => {
                            self.replaced.push((range.clone(), SPACE.to_owned()))
                        }
                        _ => self.hidden.push(range.clone()),
                    }
                    if words[piece.range].starts_with('`') {
                        self.spans.push(Span { mono: false, ..code(look, range) });
                    }
                }
                continue;
            };
            let mut span = Span::new(range.start, range.end);
            if style.bold {
                span = span.weight(700.0);
            }
            if style.italic {
                span = span.italic();
            }
            if style.code {
                span = code(look, range.clone());
            }
            if style.strike {
                self.strikes.push((range.start, range.end, None));
            }
            if span != Span::new(range.start, range.end) {
                self.spans.push(span);
            }
        }
    }

    /// The ground below a block of code and the colours in it. `lines` begins with its fence.
    fn code(&mut self, look: &Look, text: &str, lines: &[Line]) {
        let inside = lines[1..].iter().take_while(|it| it.kind == Kind::Code).count();
        let end = lines.get(inside + 1).unwrap_or(&lines[inside]).end;
        let t = &look.theme.t;
        let ground = |ink: Color, around: f32| {
            let fill = LineFill::new(lines[0].start, end).bg(ink).radius(size::CONTROL_RADIUS);
            fill.outset(around, CODE_BELOW + around)
        };
        // On a light ground the fill alone is hardly seen, so there is an edge below it.
        if !look.theme.dark {
            self.fills.push(ground(t.border, 1.0));
            self.fills.push(ground(t.background, 0.0));
        }
        self.fills.push(ground(t.muted, 0.0));
        if inside == 0 {
            return;
        }
        let (start, end) = (lines[1].start, lines[inside].end);
        self.drawn.push((end, CODE_BELOW, el().key(format!("below-{start}"))));
        self.spans.push(Span::new(start, end).mono().size(look.theme.fonts.code.size));
        let language = language(&text[lines[0].start..lines[0].end]).filter(|it| !it.is_empty());
        let words = Highlighter::builtin().highlight(language, &text[start..end]);
        self.spans.extend(look.theme.syntax.spans(&words, start));
    }

    /// One bar beside all lines of a quote.
    fn quotes(&mut self, look: &Look, lines: &[Line]) {
        let ink = look.theme.t.foreground;
        for quote in lines.chunk_by(|a, b| a.kind == b.kind).filter(|it| it[0].kind == Kind::Quote) {
            let fill = LineFill::new(quote[0].start, quote[quote.len() - 1].end);
            self.fills.push(fill.left_bar(2.0, ink.alpha(ink.a * 0.35)).radius(0.0).outset_y(1.6));
        }
    }
}

/// How far the words stand from the numbers of the list that the item at `at` is in. The widest number counts.
fn numbers(look: &Look, text: &str, lines: &[Line], at: usize) -> f32 {
    let alike = |it: &&Line| it.kind == lines[at].kind;
    let list = |it: &&Line| matches!(it.kind, Kind::Item { .. });
    let digits = |it: &Line| text[it.start..it.body].bytes().filter(u8::is_ascii_digit).count();
    let before = lines[..at].iter().rev().take_while(list).filter(alike);
    let widest = before.chain(lines[at..].iter().take_while(list).filter(alike)).map(digits).max();
    let digit = look.theme.fonts.prompt.size * DIGIT;
    ITEM.max(digit * (widest.unwrap_or(1) + 2) as f32)
}

/// What stands before the words of an item, which begin at `x`.
fn signed(look: &Look, text: &str, line: &Line, sign: Sign, depth: usize, x: f32) -> El {
    let t = &look.theme.t;
    let style = look.theme.fonts.prompt;
    let high = style.line_px();
    match sign {
        Sign::Number => {
            let number = text[line.start..line.body].trim().to_owned();
            let number = rune::text(number).font(style.features("'tnum'")).color(t.foreground);
            row().w(x).h(high).pr(NUMBER_GAP).center_y().justify_end().child(number).a11y_hidden()
        }
        Sign::Bullet => {
            let dot = el().size(5.0, 5.0).absolute(x - 16.0, (high - 5.0) / 2.0).a11y_hidden();
            match depth {
                0 => dot.radius(2.5).fill(t.foreground),
                1 => dot.radius(2.5).border(1.0, t.foreground),
                _ => dot.fill(t.foreground),
            }
        }
        Sign::Task(done) => {
            let start = line.start;
            let label = look.texts.task_checkbox.replace("{}", text[line.body..line.end].trim());
            // It takes a press also a little beside the box.
            row()
                .size(PRESSED, PRESSED)
                .center()
                .absolute(x - TASK - (PRESSED - BOX) / 2.0, (high - PRESSED) / 2.0)
                .child(tick(look.theme.dark, done))
                .role("checkbox")
                .label(label)
                .checked(done)
                .cursor(Cursor::Pointer)
                .on_press(move |app: &mut App| keys::tick(app.draft_mut(), start))
        }
    }
}

/// A box to tick, as browsers draw it.
pub fn tick(dark: bool, done: bool) -> El {
    let pick = |in_dark: u32, in_light: u32| Color::srgb(if dark { in_dark } else { in_light });
    let face = row().size(BOX, BOX).center().radius(2.5);
    if done {
        let sign = icon(&icons::CHECK, 13.0).color(pick(0x3b3b3b, 0xffffff)).a11y_hidden();
        face.fill(pick(0x99c8ff, 0x0075ff)).child(sign)
    } else {
        face.fill(pick(0x3b3b3b, 0xffffff)).border(1.0, pick(0x858585, 0x767676))
    }
}
