//! How a message looks while it is written. The text stays as it was typed: marks are hidden or drawn in another way.

use std::ops::Range;

use crucible_kit::Look;
use crucible_theme::{icons, language_icon, size};
use rune::{Color, El, LineFill, LineLayout, Span, TextEdit, col, el, icon, row, text};
use rune_kit::syntax::Highlighter;

use super::inline::{pieces, regions};
use super::lines::{Kind, Line, Sign, language, lines};

/// Around lists, quotes and code, and around headings.
const GAP: f32 = 10.4;
const ABOVE_HEADING: f32 = 20.0;
const BELOW_HEADING: f32 = 8.0;
/// How far the words of an item stand from its list, and those of a task.
const ITEM: f32 = 20.0;
const TASK: f32 = 23.2;
const TASK_DEEPER: f32 = 22.0;
const QUOTE: f32 = 14.8;
const CODE_PAD: f32 = 12.0;
const BOX: f32 = 15.2;
/// What is drawn over a line takes no room below it.
const NONE: f32 = 0.01;

#[derive(Default)]
pub struct Shown {
    pub hidden: Vec<Range<usize>>,
    pub spans: Vec<Span>,
    pub strikes: Vec<(usize, usize, Option<Color>)>,
    pub layouts: Vec<LineLayout>,
    pub fills: Vec<LineFill>,
    /// What stands below the line at a place, and how high.
    pub drawn: Vec<(usize, f32, El)>,
}

pub fn shown(edit: &TextEdit, look: &Look) -> Shown {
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
                    _ => ITEM * (depth + 1) as f32,
                };
                layout = beside(x);
                let sign = signed(look, &text[line.start..line.body], sign, depth, x);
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
                    shown.over(
                        look,
                        at,
                        line,
                        header(look, language(&text[all.clone()]).unwrap_or_default()),
                    );
                } else {
                    // Its line goes as well.
                    shown.hidden.push(line.start - 1..line.end);
                }
                if opens {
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
    shown
}

fn beside(x: f32) -> LineLayout {
    LineLayout { first_line_x: x, wrap_x: x, nowrap: false }
}

fn faint(look: &Look, range: Range<usize>) -> Span {
    let ink = look.theme.t.muted_foreground;
    Span::new(range.start, range.end).color(ink.alpha(ink.a * 0.75))
}

/// The room between two lines. Of two that ask for some, the larger counts.
fn gap(above: Kind, below: Kind) -> f32 {
    let after = match above {
        Kind::Heading(_) => BELOW_HEADING,
        Kind::Item { .. } | Kind::Quote | Kind::Rule | Kind::Fence { opens: false } => GAP,
        Kind::Words | Kind::Code | Kind::Fence { opens: true } => 0.0,
    };
    let before = match below {
        Kind::Heading(_) => ABOVE_HEADING,
        Kind::Item { .. } | Kind::Quote | Kind::Rule | Kind::Fence { opens: true } => GAP,
        Kind::Words | Kind::Code | Kind::Fence { opens: false } => 0.0,
    };
    match (above, below) {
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
        let t = &look.theme.t;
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
                    self.hidden.push(range);
                }
                continue;
            };
            let mut span = Span::new(range.start, range.end);
            if style.bold {
                span = span.weight(600.0);
            }
            if style.italic {
                span = span.italic();
            }
            if style.code {
                let ground = t.muted_foreground.alpha(t.muted_foreground.a * 0.12);
                span = span.mono().size(look.theme.fonts.prompt.size * 0.92).bg(ground, 3.0);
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
        let fill = LineFill::new(lines[0].start, end).bg(look.theme.t.muted).radius(size::CONTROL_RADIUS);
        self.fills.push(fill);
        if inside == 0 {
            return;
        }
        let (start, end) = (lines[1].start, lines[inside].end);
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
            self.fills.push(fill.left_bar(2.0, ink.alpha(ink.a * 0.35)).radius(0.0));
        }
    }
}

/// What stands before the words of an item, which begin at `x`.
fn signed(look: &Look, written: &str, sign: Sign, depth: usize, x: f32) -> El {
    let t = &look.theme.t;
    let style = look.theme.fonts.prompt;
    let high = style.line_px();
    match sign {
        Sign::Number => {
            let number = text(written.trim().to_owned()).font(style).color(t.foreground);
            row().w(x).h(high).pr(3.5).center_y().justify_end().child(number)
        }
        Sign::Bullet => {
            let dot = el().size(5.0, 5.0).absolute(x - 13.0, (high - 5.0) / 2.0);
            match depth {
                0 => dot.radius(2.5).fill(t.foreground),
                1 => dot.radius(2.5).border(1.0, t.foreground),
                _ => dot.fill(t.foreground),
            }
        }
        Sign::Task(done) => {
            let face = row().size(BOX, BOX).center().radius(3.0).absolute(x - TASK, (high - BOX) / 2.0);
            if done {
                face.fill(t.primary).child(icon(&icons::CHECK, 12.0).color(t.primary_foreground))
            } else {
                face.border(1.0, t.muted_foreground)
            }
        }
    }
}

/// Which language a block of code is in.
fn header(look: &Look, language: &str) -> El {
    let sign = language_icon(language);
    let name = if language.is_empty() { "text" } else { language };
    row()
        .w_full()
        .h(look.theme.fonts.prompt.line_px())
        .px(CODE_PAD)
        .gap(6.0)
        .center_y()
        .child(icon(&sign.icon, 14.0).color(sign.color(look.theme.dark)).a11y_hidden())
        .child(text(name.to_owned()).font(crucible_theme::font::SMALL).color(look.theme.t.muted_foreground))
}
