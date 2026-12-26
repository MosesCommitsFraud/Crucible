//! Text with Markdown, as both sides write it.

use crucible_kit::chip::Refers;
use crucible_kit::{Button, Kind, Link, Look, Place, Size, chip, diagram, is_web};
use crucible_theme::{Tokens, file_icon, font, icons, language_icon};
use rune::{Color, Cursor, El, Icon, InlineBox, LinkPaint, Span, Tx, col, icon, row, spacer};
use rune_kit::markdown::{self, CodeFrame, DiagramFrame, Dialect, InlineBoxItem, InlineDecorations};
use rune_kit::{Case, Highlight, Markdown, MarkdownStyle};

use crate::callout::{self, CALLOUT};
use crate::named::{self, KEY, MACHINE, MODEL, NUMBER, QUOTE, SKILL, TABLE, Writer};
use crate::run::command;
use crate::table::longest_run;
use crate::view::Rows;
use crate::{Access, Chat, TableShown};

/// Above the words of a code block, whose own padding comes on top of it.
const CODE_HEADER: f32 = 30.6;
/// Between the sign of a file and its name.
const SIGN_GAP: f32 = 2.8;
/// Where the room is not known.
const SMALLEST_DIAGRAM: f32 = 280.0;

/// What an agent wrote outside of the conversation. The `id` tells it from others.
pub fn prose<S: 'static>(chat: &Chat, look: &Look, access: Access<S>, id: &str, said: &str) -> Markdown {
    Rows { chat, look, wide: 0.0, now: 0, numbers: false, access }.prose(
        id,
        said,
        false,
        look.theme.markdown(),
    )
}

/// What the user names a skill by, and what it does.
pub(crate) type Named = (String, String);

/// What a message of the user may name.
#[derive(Clone)]
pub(crate) struct Names {
    pub(crate) skills: Vec<Named>,
    /// The accounts of the models in it, with the logos of their agents.
    pub(crate) logos: Vec<(String, Logo)>,
}

pub type Logo = (&'static Icon, Option<Color>);

/// Where the user names something, and how wide a line is there.
#[derive(Clone)]
struct Chips<S> {
    look: Look,
    access: Access<S>,
    names: Names,
    wide: f32,
    found: Option<String>,
}

impl<S: 'static> Chips<S> {
    /// What stands in place of a name. A pull request or an issue stays a link, as it does with the agent.
    fn chip(&self, at: usize, name: &str, url: &str) -> Option<(InlineBox, El)> {
        let link = mentioned(url);
        let name = &name.replace(named::JOINER, "");
        let sign = match &link {
            Some(Link::Web(_) | Link::Number(_)) => return None,
            Some(Link::Thread(_)) => &icons::MESSAGES_SQUARE,
            Some(Link::File(place)) if place.path.ends_with(['/', '\\']) => &icons::FOLDER,
            Some(Link::File(place)) => &file_icon(&place.path).icon,
            None if url.starts_with(QUOTE) => &icons::QUOTE,
            None if url.starts_with(MACHINE) => &icons::SERVER,
            None if url.starts_with(KEY) => &icons::LOCK,
            None if url.starts_with(SKILL) => &icons::BOX,
            // A folder that is not said in full leads nowhere.
            None if url.ends_with(['/', '\\']) => &icons::FOLDER,
            None => {
                let account = url.strip_prefix(MODEL)?.split_once('/')?.0;
                self.names.logos.iter().find(|it| it.0 == account).map_or(&icons::AGENT, |it| it.1.0)
            }
        };
        let found = self.found.as_ref().is_some_and(|it| name.to_lowercase().contains(&it.to_lowercase()));
        let refers = match &link {
            Some(Link::Thread(_)) => Refers::Talk,
            None if url.starts_with(QUOTE) => Refers::Talk,
            None if [MACHINE, KEY, SKILL, MODEL].iter().any(|it| url.starts_with(it)) => Refers::Tool,
            _ => Refers::File,
        };
        let (slot, face) = chip::chip(&self.look, (refers, sign), name, font::CHAT, self.wide, found);
        let face = face.key(format!("named-{at}")).a11y_hidden();
        if let Some(item) = url.strip_prefix(QUOTE).and_then(|it| it.parse().ok()) {
            let show = self.access.show_answer;
            let face = chip::leads(&self.look, refers, face)
                .on_press(move |state: &mut S, tx: &mut Tx| show(state, item, tx));
            return Some((slot, face));
        }
        let Some(link) = link else {
            let detail =
                url.strip_prefix(SKILL).and_then(|it| self.names.skills.iter().find(|own| own.0 == it));
            let detail = detail.map(|it| it.1.as_str()).filter(|it| !it.is_empty());
            return Some((
                slot,
                match detail {
                    Some(detail) => face.help(detail.to_owned()),
                    None => face,
                },
            ));
        };
        let (follow, offer, offered) = (self.access.follow, self.access.offer_link, link.clone());
        let face = chip::leads(&self.look, refers, face)
            .on_press(move |state: &mut S, tx: &mut Tx| follow(state, link.clone(), tx))
            .on_secondary_press(move |state: &mut S, at, _: &mut Tx| offer(state, offered.clone(), at));
        Some((slot, face))
    }
}

/// How a text is drawn, and the parts of it that are drawn on their own.
struct Written<S> {
    look: Look,
    access: Access<S>,
    style: MarkdownStyle,
    /// Nothing for what an agent wrote.
    names: Option<Names>,
    /// What the user looks for in it, and whether this is the text the search is at.
    found: Option<(String, bool)>,
    /// How wide a diagram may be.
    wide: f32,
    /// Whether `#12` stands for a pull request or an issue.
    numbers: bool,
}

impl<S: 'static> Rows<'_, S> {
    pub(crate) fn prose(&self, id: &str, said: &str, streaming: bool, style: MarkdownStyle) -> Markdown {
        self.written(id, said, streaming, style, None, None)
    }

    /// With the words marked that the user looks for.
    pub(crate) fn written(
        &self,
        id: &str,
        said: &str,
        streaming: bool,
        style: MarkdownStyle,
        names: Option<Names>,
        found: Option<(&str, bool)>,
    ) -> Markdown {
        let (wrap, turned) = (self.look.wrap, self.chat.turned(&turned_of(id)));
        let sources = self.chat.turned(&sources_of(id));
        let found = found.map(|it| (it.0.to_owned(), it.1));
        let key = (self.look.theme.dark, self.look.math, id.to_owned(), found.clone());
        let written = Written {
            look: self.look.clone(),
            access: self.access,
            style,
            names,
            found,
            wide: self.wide,
            numbers: self.numbers,
        };
        let diagram_key = (key.clone(), self.wide.to_bits(), wrap, turned.clone(), sources.clone());
        let diagram = written.diagram_frame(id, wrap, turned.clone(), sources);
        written
            .markdown(said, true)
            .key(format!("md-{id}"))
            .streaming(streaming)
            .code_wrap_key((wrap, turned.clone()))
            .code_wrap(move |index, _| wrap != turned.contains(&index))
            .code_frame_key(key)
            .code_frame(written.code_frame(id))
            .diagram_frame_key(diagram_key)
            .diagram_frame(diagram)
    }
}

impl<S> Clone for Written<S> {
    fn clone(&self) -> Self {
        Self {
            look: self.look.clone(),
            access: self.access,
            style: self.style.clone(),
            names: self.names.clone(),
            found: self.found.clone(),
            wide: self.wide,
            numbers: self.numbers,
        }
    }
}

impl<S: 'static> Written<S> {
    /// `tables` says whether they are set apart.
    fn markdown(&self, said: &str, tables: bool) -> Markdown {
        let theme = &self.look.theme;
        let (follow, offer, dark, t) = (self.access.follow, self.access.offer_link, theme.dark, theme.t);
        let hover = self.access.hover_link;
        let talk = Refers::Talk.ink(&self.look);
        let writer = self
            .names
            .as_ref()
            .map_or(Writer::Agent, |it| Writer::User(it.skills.iter().map(|it| it.0.clone()).collect()));
        let transform = named::transform(writer, tables, self.look.math, self.numbers);
        let marks = self.found.as_ref().map(|(words, current)| {
            let found =
                markdown::find_with_transform(said, words, Case::Insensitive, Dialect::new(), &transform);
            let paint = if *current { Highlight::current() } else { Highlight::new() };
            found.into_iter().map(move |it| (it, paint.clone()))
        });
        let mine = self.names.is_some();
        let chips = self.names.clone().map(|names| Chips {
            look: self.look.clone(),
            access: self.access,
            names,
            wide: crate::message::line_width(self.wide),
            found: self.found.as_ref().map(|it| it.0.clone()),
        });
        let shown = Markdown::new(said)
            // The frame around the code has the look of the block.
            .style(self.style.clone().code_block(Color::TRANSPARENT, Color::TRANSPARENT))
            .input_transform(transform)
            .selectable(true)
            .scroll_wide(true)
            // Only the blocks and rows of tables in sight are laid out.
            .windowed(true)
            // Agents may quote anything, so nothing else opens.
            .link_targets(move |url| {
                let named = [SKILL, KEY, MACHINE, MODEL, QUOTE].iter().any(|it| url.starts_with(it));
                if named { mine } else { mentioned(url).is_some() }
            })
            .link_style(move |url| {
                let ink = sign_ink(url, talk, &t)?;
                let look = Span::default().color(ink).weight(500.0).underline(Color::TRANSPARENT);
                Some((look, LinkPaint::new().color(ink)))
            })
            .on_inline_text(move |ctx, said| {
                if let Some(chips) = &chips {
                    let named = ctx.links().iter().enumerate().filter_map(|(at, (from, to, url))| {
                        let (slot, face) = chips.chip(at, said.get(*from..*to)?, url)?;
                        Some(InlineBoxItem::replace(*from..*to, slot, face))
                    });
                    return named.fold(InlineDecorations::new(), InlineDecorations::with_inline_box);
                }
                let signs = ctx.links().iter().filter_map(|(from, _, url)| {
                    let ink = sign_ink(url, talk, &t)?;
                    let sign = match mentioned(url) {
                        Some(Link::Thread(_)) => (&icons::MESSAGES_SQUARE, ink),
                        Some(Link::File(place)) if place.path.ends_with(['/', '\\']) => (&icons::FOLDER, ink),
                        Some(Link::File(place)) => {
                            let sign = file_icon(&place.path);
                            (&sign.icon, sign.color(dark))
                        }
                        _ => return None,
                    };
                    Some((*from, sign))
                });
                signs.fold(InlineDecorations::new(), |all, (from, (sign, ink))| {
                    let side = ctx.font().size;
                    let sign = icon(sign, side).color(ink).a11y_hidden();
                    let slot =
                        InlineBox::new(side + SIGN_GAP, side).baseline(side * 0.83).keep_with_next(true);
                    all.with_box_at(from, slot, row().w(side + SIGN_GAP).child(sign))
                })
            })
            .on_inline_text_key((dark, self.wide.to_bits(), self.found.clone()))
            .on_link_key(0)
            .on_link_tx(move |state: &mut S, url, tx: &mut Tx| {
                if let Some(link) = mentioned(url) {
                    follow(state, link, tx);
                }
            })
            .on_link_hover_key(0)
            .on_link_hover(move |state: &mut S, url, at, tx: &mut Tx| {
                hover(state, url.and_then(mentioned).zip(at), tx);
            })
            .on_link_secondary_key(0)
            .on_link_secondary(move |state: &mut S, url, at, _| {
                if let Some(link) = mentioned(url) {
                    offer(state, link, at);
                }
            });
        match marks {
            Some(marks) => shown.highlights(marks),
            None => shown,
        }
    }

    /// A table, and below it a way to copy it.
    fn table(&self, id: &str, index: usize, source: &str) -> El {
        let copy = self.access.copy_table;
        let name = self.look.texts.copy_table;
        let (menu, source) = (table_key(id, index), source.to_owned());
        let table = self.markdown(&source, false).key("table").build(&self.look.theme.kit);
        let button = Button::sign(&icons::COPY, name).kind(Kind::GhostMuted).size(Size::Xs).sign_size(12.0);
        let button = button.help(name).face(&self.look).key(format!("{menu}-trigger"));
        let button = button.on_press(move |state: &mut S| {
            copy(state, TableShown { menu: menu.clone(), source: source.clone() })
        });
        let below = row().key("below").w_full().pt(2.0).justify_end().child(button.mr(-4.0));
        col().key(format!("table-{index}")).w_full().child(table).child(below)
    }

    /// What is in it is drawn like the rest, except that its code has no buttons.
    fn callout(&self, kind: &str, index: usize, source: &str) -> El {
        let said = self.markdown(&callout::inside(kind, source), false).style(self.style.clone());
        callout::view(&self.look, kind, index, said.key("text").build(&self.look.theme.kit))
    }

    /// Says above the code what language it is, and has a way to copy it and to wrap its lines.
    fn code_frame(&self, id: &str) -> impl Fn(El, &CodeFrame<'_>) -> El + use<S> {
        let (id, own, turned) = (id.to_owned(), self.clone(), turned_of(id));
        move |card, code| {
            if code.language == Some(TABLE) {
                return own.table(&id, code.index, code.source);
            }
            if let Some(kind) = code.language.and_then(|it| it.strip_prefix(CALLOUT)) {
                return own.callout(kind, code.index, code.source);
            }
            let mut buttons = vec![own.wrap(&turned, code.index, code.wrapped)];
            if !code.open
                && let Some(command) = command(code.language.unwrap_or_default(), code.source)
            {
                let run = own.access.run;
                let button = code_button(&icons::PLAY, own.look.texts.run_in_terminal);
                let press = move |state: &mut S, tx: &mut Tx| run(state, &command, tx);
                buttons.push(button.build(&own.look, press).key("run"));
            }
            buttons.push(own.copy(code.source));
            own.framed(code.index, code.language.unwrap_or_default(), buttons, card)
        }
    }

    /// A diagram stands for itself. Until it is all there, and when the user asks for it, its code is shown.
    fn diagram_frame(
        &self,
        id: &str,
        wrap: bool,
        turned: Vec<usize>,
        sources: Vec<usize>,
    ) -> impl Fn(El, &DiagramFrame<'_>) -> El + use<S> {
        let (own, wraps, shows) = (self.clone(), turned_of(id), sources_of(id));
        move |card, shown| {
            let (look, texts) = (&own.look, own.look.texts);
            let source = shown.source;
            let as_code = sources.contains(&shown.index);
            let (key, write) = (format!("{shows}{}", shown.index), own.access.write);
            let (glyph, name) = if as_code {
                (&icons::WORKFLOW, texts.show_diagram)
            } else {
                (&icons::CODE, texts.show_code)
            };
            let turn = code_button(glyph, name);
            let turn = turn.build(look, move |state: &mut S| write(state).toggle(&key, false)).key("turn");
            if as_code || shown.open {
                let wrapped = wrap != turned.contains(&shown.index);
                let fence = "`".repeat(longest_run(source).max(2) + 1);
                let code = Markdown::new(format!("{fence}\n{}\n{fence}", source.trim_end()))
                    .style(own.style.clone().code_block(Color::TRANSPARENT, Color::TRANSPARENT))
                    .selectable(true)
                    .scroll_wide(true)
                    .code_wrap_key(wrapped)
                    .code_wrap(move |_, _| wrapped)
                    .key("code")
                    .build(&look.theme.kit);
                let mut buttons = vec![own.wrap(&wraps, shown.index, wrapped)];
                buttons.extend((!shown.open).then_some(turn));
                buttons.push(own.copy(source));
                return own.framed(shown.index, "mermaid", buttons, code);
            }
            let room = [own.wide.max(SMALLEST_DIAGRAM), f32::INFINITY];
            let drawn = diagram(&look.theme, source, room).map_or(card, |it| it.el);
            let (enlarge, whole) = (own.access.enlarge_diagram, source.to_owned());
            let drawn = row()
                .key("drawn")
                .w_full()
                .justify_center()
                .radius(6.0)
                .cursor(Cursor::ZoomIn)
                .role("button")
                .label(texts.expand_diagram)
                .focusable(true)
                .on_press(move |state: &mut S| enlarge(state, whole.clone()))
                .child(drawn);
            let buttons = row().key("buttons").w_full().pt(7.0).pr(7.0).gap(2.0).justify_end();
            let buttons = buttons.child(turn).child(own.copy(source));
            col().key(format!("diagram-{}", shown.index)).w_full().child(buttons).child(drawn)
        }
    }

    fn wrap(&self, turned: &str, index: usize, wrapped: bool) -> El {
        let texts = self.look.texts;
        let (key, write) = (format!("{turned}{index}"), self.access.write);
        let name = if wrapped { texts.no_wrap_lines } else { texts.wrap_lines };
        let button = code_button(&icons::TEXT_WRAP, name).on(wrapped);
        button.build(&self.look, move |state: &mut S| write(state).toggle(&key, false)).key("wrap")
    }

    fn copy(&self, source: &str) -> El {
        let source = source.to_owned();
        let button = code_button(&icons::COPY, self.look.texts.copy_code);
        button.build(&self.look, move |_: &mut S, tx: &mut Tx| tx.copy(source.clone())).key("copy")
    }

    fn framed(&self, index: usize, language: &str, buttons: Vec<El>, code: El) -> El {
        let theme = &self.look.theme;
        let sign = language_icon(language);
        let header = row()
            .key("header")
            .w_full()
            .h(CODE_HEADER)
            .pl(12.0)
            .pr(7.0)
            .pt(7.0)
            .gap(2.0)
            .center_y()
            .child(icon(&sign.icon, 14.0).key("sign").color(sign.color(theme.dark)).a11y_hidden())
            .child(spacer())
            .children(buttons);
        // On a light ground the fill alone is hardly seen.
        let edge = if theme.dark { Color::TRANSPARENT } else { theme.t.border };
        col()
            .key(format!("code-{index}"))
            .w_full()
            .radius(8.0)
            .fill(theme.t.muted)
            .border(1.0, edge)
            .child(header)
            .child(code)
    }
}

fn code_button<'a>(glyph: &'static Icon, name: &'a str) -> Button<'a> {
    Button::sign(glyph, name).kind(Kind::GhostMuted).size(Size::Xs).sign_size(12.0).help(name)
}

/// What the keys begin with under which code blocks are remembered whose lines wrap other than usual. The place of
/// the block follows.
pub(crate) fn turned_of(id: &str) -> String {
    format!("wrap-{id}-")
}

/// The same for the diagrams that are shown as code.
fn sources_of(id: &str) -> String {
    format!("source-{id}-")
}

/// The key of the menu with the ways to copy a table.
fn table_key(id: &str, index: usize) -> String {
    format!("table-{id}-{index}")
}

/// Files and threads that an agent names have a sign before their name and a colour of their own.
fn sign_ink(url: &str, talk: Color, t: &Tokens) -> Option<Color> {
    match mentioned(url) {
        Some(Link::File(_)) => Some(t.mention),
        Some(Link::Thread(_)) => Some(talk),
        Some(Link::Web(_) | Link::Number(_)) | None => None,
    }
}

/// Where a link of an agent leads.
fn mentioned(url: &str) -> Option<Link> {
    if [MACHINE, MODEL, QUOTE].iter().any(|it| url.starts_with(it)) {
        return None;
    }
    if let Some(thread) = url.strip_prefix("thread:") {
        return Some(Link::Thread(thread.into()));
    }
    if let Some(number) = url.strip_prefix(NUMBER) {
        return Some(Link::Number(number.into()));
    }
    if is_web(url) { Some(Link::Web(url.into())) } else { Place::read(url).map(Link::File) }
}
