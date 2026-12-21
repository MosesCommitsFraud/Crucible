//! What fills the model's memory of the open thread: in all, as a map, over time and part by part. Follows the
//! context view of OpenCode Desktop (MIT, see `THIRD_PARTY_NOTICES.md`).

use crucible_chat::{Bucket, Filling, Part, Piece};
use crucible_kit::{KeepsFocus, Look, Texts, panel};
use crucible_proto::{ItemId, TurnId};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, ScrollSpec, Tx, col, el, icon, row, spacer, text};
use rune_kit::ProgressCircle;

use crate::app::App;
use crate::info::tokens;
use crate::tabs::Tab;

/// The shape the map is divided for. It keeps its division while the window changes its size.
const MAP: (f32, f32) = (480.0, 128.0);
/// The height of the columns over time.
const LEVELS: f32 = 44.0;
/// So many turns have room for a column each.
const TURNS: usize = 60;
/// So many pieces of a part are shown at first.
const PIECES: usize = 8;

/// What the user looks at there.
#[derive(Default)]
pub struct Inspected {
    /// The part whose pieces are listed.
    pub open: Option<Part>,
    pointed: Option<Part>,
    /// All of its pieces, not only the largest.
    all: bool,
}

impl App {
    pub fn toggle_context(&mut self) {
        if !self.reviewing || self.tab == Tab::Context {
            self.toggle_review();
        }
        self.turn_to(Tab::Context);
    }

    fn open_part(&mut self, part: Part) {
        let open = (self.inspected.open != Some(part)).then_some(part);
        self.inspected = Inspected { open, pointed: self.inspected.pointed, all: false };
    }

    fn point_at(&mut self, part: Part, inside: bool) {
        if inside {
            self.inspected.pointed = Some(part);
        } else if self.inspected.pointed == Some(part) {
            self.inspected.pointed = None;
        }
    }

    fn show_in_chat(&mut self, item: ItemId, tx: &mut Tx) {
        let Some(thread) = self.open else { return };
        self.chat.seek(thread, item);
        self.chat.arrive(tx);
    }
}

fn name(part: Part, texts: &Texts) -> &'static str {
    match part {
        Part::Files => texts.files_tab,
        Part::Commands => texts.part_commands,
        Part::Subagents => texts.subagents,
        Part::Web => texts.web,
        Part::Others => texts.part_others,
        Part::Images => texts.part_images,
        Part::Messages => texts.part_messages,
        Part::Thoughts => texts.part_thoughts,
        Part::System => texts.part_system,
        Part::Tools => texts.part_tools,
        Part::Mcp => texts.part_mcp,
        Part::Agents => texts.part_agents,
        Part::Rules => texts.part_rules,
        Part::Skills => texts.part_skills,
        Part::Rest => texts.part_rest,
    }
}

fn glyph(part: Part) -> &'static Icon {
    match part {
        Part::Files => &icons::FILE_TEXT,
        Part::Commands => &icons::TERMINAL_2,
        Part::Subagents => &icons::GIT_BRANCH,
        Part::Web => &icons::WORLD,
        Part::Others => &icons::TOOL,
        Part::Images => &icons::EYE,
        Part::Messages => &icons::MESSAGE,
        Part::Thoughts => &icons::BRAIN,
        Part::System => &icons::SETTINGS,
        Part::Tools => &icons::CODE,
        Part::Mcp => &icons::SERVER,
        Part::Agents => &icons::ROBOT,
        Part::Rules => &icons::LIST_DETAILS,
        Part::Skills => &icons::BOLT,
        Part::Rest => &icons::DOTS,
    }
}

fn color(part: Part, look: &Look) -> Color {
    let theme = &look.theme;
    let hues = &theme.hues;
    match part {
        Part::Files | Part::Web => hues.blue,
        Part::Commands => hues.green,
        Part::Subagents | Part::Agents => hues.violet,
        Part::Skills | Part::Images => hues.pink,
        Part::Rules | Part::Mcp => hues.orange,
        Part::Thoughts => hues.red,
        Part::Messages => theme.text,
        Part::Others | Part::System | Part::Tools | Part::Rest => theme.muted,
    }
}

/// A share of the whole. What is there but rounds to nothing says so.
fn percent(share: f32, texts: &Texts) -> String {
    let share = share * 100.0;
    let said = if share > 0.0 && share < 1.0 { "<1".to_owned() } else { format!("{share:.0}") };
    format!("{said}{}", texts.percent)
}

fn share(tokens: u64, of: u64) -> f32 {
    tokens as f32 / of.max(1) as f32
}

/// The ring in the header that fills up with the conversation and leads to what it is made of.
pub fn ring(app: &App, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let filling = app.chat.filling()?;
    let full = full(&filling)?;
    let said = format!("{}: {}", texts.context, amount(&filling, texts));
    let ring = ProgressCircle::new(full)
        .size(16.0)
        .color(level_color(full, look))
        .track_color(theme.muted.alpha(0.25))
        .build(&theme.kit)
        .a11y_hidden();
    Some(
        row()
            .key("context")
            .size(size::ROW, size::ROW)
            .center()
            .radius(size::CONTROL_RADIUS)
            .hover_fill(theme.raised)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(said.clone())
            .help(said)
            .keeps_focus()
            .child(ring)
            .on_press(App::toggle_context),
    )
}

/// `None` as long as nobody said how much fits.
fn full(filling: &Filling<'_>) -> Option<f32> {
    let size = filling.context.size.filter(|it| *it > 0)?;
    Some(share(filling.context.used, size).min(1.0))
}

fn level_color(full: f32, look: &Look) -> Color {
    if full > 0.8 { look.theme.attention } else { look.theme.accent }
}

fn amount(filling: &Filling<'_>, texts: &Texts) -> String {
    let about = if filling.measured { "" } else { "~" };
    let used = format!("{about}{}", tokens(filling.context.used, texts));
    match filling.context.size.filter(|it| *it > 0) {
        Some(size) => format!("{used} {} {}", texts.of, tokens(size, texts)),
        None => used,
    }
}

/// The tab beside the chat.
pub fn context(app: &App, look: &Look) -> El {
    let page = col()
        .key("context-page")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .role("tabpanel")
        .label(look.texts.context);
    let Some(filling) = app.chat.filling() else {
        let nothing = text(look.texts.context_nothing).font(font::UI).color(look.theme.muted).wrap();
        return page.padding(24.0).items_center().child(nothing);
    };
    let (setup, said): (Vec<_>, Vec<_>) = filling.buckets.iter().partition(|it| it.part.is_setup());
    let note = if filling.measured { look.texts.context_counted } else { look.texts.context_estimated };
    let note = text(note).key("note").font(font::SMALL).color(look.theme.muted).wrap();
    page.px(16.0)
        .pt(8.0)
        .pb(24.0)
        .gap(20.0)
        .child(summary(app, &filling, look))
        .child(map(app, &filling, look))
        .children(levels(app, &filling, look))
        .children(parts(app, "said", look.texts.conversation, &said, &filling, look))
        .children(parts(app, "setup", look.texts.outside_conversation, &setup, &filling, look))
        .child(note)
}

/// How full it is, and the parts in one line that has room for everything that fits.
fn summary(app: &App, filling: &Filling<'_>, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let full = full(filling);
    let muted = |key: &str, it: String| text(it).key(key.to_owned()).font(font::UI).color(theme.muted);
    let large = |it: String| text(it).key("share").font(font::TITLE_SMALL).color(theme.text);
    let head = row()
        .key("head")
        .w_full()
        .gap(8.0)
        .center_y()
        .children(full.map(|it| {
            let circle = ProgressCircle::new(it).size(18.0).color(level_color(it, look));
            circle.track_color(theme.muted.alpha(0.25)).build(&theme.kit).key("ring").a11y_hidden()
        }))
        .children(full.map(|it| large(percent(it, texts))))
        .child(muted("amount", amount(filling, texts)))
        .child(spacer())
        .children(app.chat.cached().map(|it| {
            muted("cached", format!("{} {}", percent(it, texts), texts.from_cache)).help(texts.cache_detail)
        }));
    let whole = filling.context.size.unwrap_or(0).max(filling.context.used);
    let segment = |it: &Bucket<'_>| {
        let dim = is_dim(app, it.part);
        el().key(format!("{:?}", it.part))
            .grow(share(it.tokens, whole) * 100.0)
            .h_full()
            .radius(1.0)
            .fill(color(it.part, look).alpha(if dim { 0.3 } else { 1.0 }))
    };
    let rail = row()
        .key("rail")
        .w_full()
        .h(6.0)
        .gap(1.0)
        .radius(2.0)
        .fill(theme.raised)
        .a11y_hidden()
        .children(filling.buckets.iter().filter(|it| share(it.tokens, whole) > 0.0025).map(segment))
        .child(el().key("free").h_full().grow(share(whole - filling.context.used, whole) * 100.0));
    col().key("summary").w_full().gap(10.0).child(head).child(rail)
}

/// The part that the pointer or else the user's choice brings out.
fn is_dim(app: &App, part: Part) -> bool {
    let chosen = app.inspected.pointed.or(app.inspected.open);
    chosen.is_some_and(|it| it != part)
}

/// The parts as tiles, each as large as it is.
fn map(app: &App, filling: &Filling<'_>, look: &Look) -> El {
    let room = (app.workspace - 32.0).max(1.0);
    let tile = |it: &Bucket<'_>, (wide, high): (f32, f32)| {
        tile(app, it, share(it.tokens, filling.context.used), (wide * room / MAP.0, high), look)
    };
    let buckets: Vec<&Bucket<'_>> =
        filling.buckets.iter().filter(|it| share(it.tokens, filling.context.used) >= 0.012).collect();
    let tiles = divide(&buckets, MAP, &tile);
    let tray = row().key("map").w_full().h(MAP.1).padding(2.0).radius(size::CONTROL_RADIUS);
    tray.fill(look.theme.panel).border(1.0, look.theme.line).children(tiles)
}

/// A squarified treemap after Bruls, Huizing and van Wijk: along the shorter side as many tiles as make them
/// squarer, then the same with the rest.
fn divide(
    buckets: &[&Bucket<'_>],
    room: (f32, f32),
    tile: &dyn Fn(&Bucket<'_>, (f32, f32)) -> El,
) -> Option<El> {
    let sum = |of: &[&Bucket<'_>]| of.iter().map(|it| it.tokens as f32).sum::<f32>();
    let all = sum(buckets);
    if all <= 0.0 {
        return None;
    }
    let (wide, high) = room;
    let upright = wide >= high;
    let (side, along) = if upright { (high, wide) } else { (wide, high) };
    // How far the worst of them is from a square.
    let worst = |count: usize| {
        let strip = sum(&buckets[..count]);
        let thick = strip / all * along;
        let ratio = |it: &&Bucket<'_>| {
            let long = it.tokens as f32 / strip * side;
            (long / thick).max(thick / long)
        };
        buckets[..count].iter().map(ratio).fold(0.0, f32::max)
    };
    let mut count = 1;
    while count < buckets.len() && worst(count + 1) <= worst(count) {
        count += 1;
    }
    let (first, others) = buckets.split_at(count);
    let part = sum(first) / all;
    let place = |it: El, share: f32| it.grow(share * 100.0).min_w(size::TARGET).min_h(size::TARGET);
    let tiles = first.iter().map(|it| {
        let share = it.tokens as f32 / sum(first);
        let own = if upright { (part * wide, share * high) } else { (share * wide, part * high) };
        let sized = if upright { tile(it, own).w_full() } else { tile(it, own).h_full() };
        place(sized, share)
    });
    let strip = if upright { col().h_full() } else { row().w_full() };
    let strip = place(strip.key("strip").children(tiles), part);
    let left = if upright { (wide * (1.0 - part), high) } else { (wide, high * (1.0 - part)) };
    let rest = divide(others, left, tile).map(|it| place(it.key("rest"), 1.0 - part));
    let whole = if upright { row() } else { col() };
    Some(whole.w_full().h_full().child(strip).children(rest))
}

fn tile(app: &App, bucket: &Bucket<'_>, share: f32, (wide, high): (f32, f32), look: &Look) -> El {
    let (theme, texts, part) = (&look.theme, look.texts, bucket.part);
    let (name, percent) = (name(part, texts), percent(share, texts));
    let dim = is_dim(app, part);
    let faded = |it: Color| if dim { it.alpha(0.45) } else { it };
    let ink = color(part, look);
    let named = wide >= name.chars().count() as f32 * 7.0 + 36.0 && high >= 26.0;
    let counted = wide >= 46.0 && high >= 46.0;
    let sign = (named || (wide >= 22.0 && high >= 22.0))
        .then(|| icon(glyph(part), 14.0).color(faded(ink)).key("sign").a11y_hidden());
    let title =
        named.then(|| text(name).key("name").font(font::SMALL_MEDIUM).color(faded(theme.text)).truncate());
    let count =
        counted.then(|| text(percent.clone()).key("count").font(font::SMALL).color(faded(theme.muted)));
    let open = app.inspected.open == Some(part);
    let said = format!("{name}: {} ({percent})", tokens(bucket.tokens, texts));
    let card = col()
        .key("card")
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .clip_rounded(4.0)
        .radius(4.0)
        .fill(ink.alpha(if dim { 0.07 } else { 0.16 }))
        .border(1.0, ink.alpha(if open { 0.8 } else { 0.22 }))
        .hover(ink.alpha(0.24));
    let card = if named || counted { card.px(8.0).py(5.0).gap(1.0) } else { card.center() };
    let card = card.child(row().key("title").gap(5.0).center_y().min_w(0.0).children(sign).children(title));
    el().key(format!("{part:?}"))
        .padding(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said.clone())
        .help(said)
        .on_hover_change(move |app: &mut App, inside, _| app.point_at(part, inside))
        .on_press(move |app: &mut App| app.open_part(part))
        .child(card.children(count))
}

/// How full it was after each turn. Each column leads to its turn.
fn levels(app: &App, filling: &Filling<'_>, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let levels = app.chat.levels();
    let shown = &levels[levels.len().saturating_sub(TURNS)..];
    if shown.len() < 2 {
        return None;
    }
    let most = shown.iter().map(|it| it.used).max().unwrap_or(1).max(filling.context.used);
    let columns = shown.iter().enumerate().map(|(at, level)| {
        let turn: TurnId = level.turn;
        let label =
            format!("{} {}: {}", texts.turn, levels.len() - shown.len() + at + 1, tokens(level.used, texts));
        col()
            .key(turn.to_string())
            .grow(1.0)
            .min_w(0.0)
            .max_w(28.0)
            .h_full()
            .justify_end()
            .cursor(Cursor::Pointer)
            .role("button")
            .label(label.clone())
            .help(label)
            .on_press(move |app: &mut App, tx: &mut Tx| {
                if let Some(item) = app.chat.first_of(turn) {
                    app.show_in_chat(item, tx);
                }
            })
            .child(
                el().key("bar")
                    .w_full()
                    .h((share(level.used, most) * LEVELS).max(2.0))
                    .radius(2.0)
                    .fill(theme.accent.alpha(0.75))
                    .hover(theme.accent),
            )
    });
    let gap = if shown.len() > 30 { 1.0 } else { 3.0 };
    let columns = row().key("columns").w_full().h(LEVELS).gap(gap).items_end().children(columns);
    Some(col().key("levels").w_full().gap(8.0).child(heading(texts.after_each_turn, "", look)).child(columns))
}

fn heading(name: &str, count: &str, look: &Look) -> El {
    row()
        .key("heading")
        .w_full()
        .center_y()
        .child(text(name.to_owned()).key("name").font(font::UI_MEDIUM).color(look.theme.text))
        .child(spacer())
        .child(text(count.to_owned()).key("count").font(font::UI).color(look.theme.muted))
}

/// The parts of one kind, the largest first. A pressed one lists what it is made of.
fn parts(
    app: &App,
    key: &str,
    name: &str,
    buckets: &[&Bucket<'_>],
    filling: &Filling<'_>,
    look: &Look,
) -> Option<El> {
    let sum: u64 = buckets.iter().map(|it| it.tokens).sum();
    let lines = buckets.iter().flat_map(|it| {
        let open = app.inspected.open == Some(it.part);
        std::iter::once(line(app, it, filling, look))
            .chain(open.then(|| pieces(app, it, look)).into_iter().flatten())
    });
    let lines = panel(look, lines).key("lines");
    let heading = heading(name, &tokens(sum, look.texts), look);
    (!buckets.is_empty()).then(|| col().key(key.to_owned()).w_full().gap(8.0).child(heading).child(lines))
}

fn line(app: &App, bucket: &Bucket<'_>, filling: &Filling<'_>, look: &Look) -> El {
    let (theme, texts, part) = (&look.theme, look.texts, bucket.part);
    let part_of = share(bucket.tokens, filling.context.used);
    let open = app.inspected.open == Some(part);
    let opens = !bucket.pieces.is_empty() || part == Part::Rest;
    let number = |key: &str, it: String, wide: f32, ink: Color| {
        let it = text(it).font(font::UI).color(ink);
        row().key(key.to_owned()).w(wide).justify_end().child(it)
    };
    let bar = row()
        .key("bar")
        .w(72.0)
        .h(4.0)
        .radius(2.0)
        .fill(theme.raised)
        .a11y_hidden()
        .child(el().key("used").h_full().radius(2.0).grow(part_of * 100.0).fill(color(part, look)))
        .child(el().key("free").h_full().grow((1.0 - part_of) * 100.0));
    let name = name(part, texts);
    let line = row()
        .key(format!("{part:?}"))
        .w_full()
        .h(32.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .on_hover_change(move |app: &mut App, inside, _| app.point_at(part, inside))
        .child(icon(glyph(part), size::ICON).color(color(part, look)).key("sign").a11y_hidden())
        .child(text(name).key("name").font(font::UI).color(theme.text).truncate().grow(1.0).shrink())
        .child(bar)
        .child(number("tokens", tokens(bucket.tokens, texts), 44.0, theme.text))
        .child(number("share", percent(part_of, texts), 40.0, theme.muted));
    if !opens {
        return line.role("listitem");
    }
    line.hover_fill(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{name}: {} ({})", tokens(bucket.tokens, texts), percent(part_of, texts)))
        .expanded(open)
        .focusable(true)
        .on_press(move |app: &mut App| app.open_part(part))
}

fn pieces(app: &App, bucket: &Bucket<'_>, look: &Look) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let most = if app.inspected.all { usize::MAX } else { PIECES };
    let mut lines: Vec<El> =
        bucket.pieces.iter().take(most).enumerate().map(|(at, it)| piece(at, it, look)).collect();
    let more = bucket.pieces.len().saturating_sub(most);
    if more > 0 {
        let said = (texts.more_threads)(more);
        lines.push(
            row()
                .key("more")
                .w_full()
                .h(size::STEP)
                .pl(36.0)
                .center_y()
                .hover_fill(theme.raised)
                .cursor(Cursor::Pointer)
                .role("button")
                .label(said.clone())
                .keeps_focus()
                .on_press(|app: &mut App| app.inspected.all = true)
                .child(text(said).font(font::SMALL).color(theme.muted)),
        );
    }
    if bucket.part == Part::Rest {
        let note = text(texts.part_rest_detail).font(font::SMALL).color(theme.muted).wrap();
        lines.push(row().key("rest-note").w_full().pl(36.0).pr(12.0).pb(8.0).child(note.shrink()));
    }
    lines
}

fn piece(at: usize, piece: &Piece<'_>, look: &Look) -> El {
    let theme = &look.theme;
    let line = row()
        .key(format!("piece-{at}"))
        .w_full()
        .h(size::STEP)
        .pl(36.0)
        .pr(12.0)
        .gap(8.0)
        .center_y()
        .child(
            text(piece.name.to_owned())
                .key("name")
                .font(font::SMALL)
                .color(theme.text)
                .truncate()
                .grow(1.0)
                .shrink(),
        )
        .child(text(tokens(piece.tokens, look.texts)).key("tokens").font(font::SMALL).color(theme.muted));
    let Some(item) = piece.item else { return line.role("listitem") };
    line.hover_fill(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {}", look.texts.show_in_chat, piece.name))
        .help(look.texts.show_in_chat)
        .focusable(true)
        .on_press(move |app: &mut App, tx: &mut Tx| app.show_in_chat(item, tx))
}
