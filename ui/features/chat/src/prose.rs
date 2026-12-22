//! Text with Markdown, as both sides write it.

use crucible_kit::{Button, Kind, Link, Look, Place, Size, is_web};
use crucible_theme::{file_icon, icons, language_icon};
use rune::{Color, El, InlineBox, LinkPaint, Span, Tx, col, icon, row, spacer};
use rune_kit::markdown::{self, CodeFrame, Dialect, InlineDecorations};
use rune_kit::{Case, Highlight, Markdown, MarkdownStyle};

use crate::named::{self, SKILL, TABLE, Writer};
use crate::view::Rows;
use crate::{Access, Chat, TableShown};

/// Above the words of a code block, whose own padding comes on top of it.
const CODE_HEADER: f32 = 30.6;
/// Between the sign of a file and its name.
const SIGN_GAP: f32 = 2.8;

/// What an agent wrote outside of the conversation. The `id` tells it from others.
pub fn prose<S: 'static>(chat: &Chat, look: &Look, access: Access<S>, id: &str, said: &str) -> Markdown {
    Rows { chat, look, wide: 0.0, now: 0, access }.prose(id, said, false, look.theme.markdown())
}

/// What the user names a skill by, and what it does.
pub(crate) type Named = (String, String);

/// How a text is drawn, and the parts of it that are drawn on their own.
struct Written<S> {
    look: Look,
    access: Access<S>,
    style: MarkdownStyle,
    /// The skills the user names, or nothing for what an agent wrote.
    skills: Option<Vec<Named>>,
    /// What the user looks for in it, and whether this is the text the search is at.
    found: Option<(String, bool)>,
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
        skills: Option<Vec<Named>>,
        found: Option<(&str, bool)>,
    ) -> Markdown {
        let (wrap, turned) = (self.look.wrap, self.chat.turned(id));
        let found = found.map(|it| (it.0.to_owned(), it.1));
        let key = (self.look.theme.dark, id.to_owned(), found.clone());
        let written = Written { look: self.look.clone(), access: self.access, style, skills, found };
        written
            .markdown(said, true)
            .key(format!("md-{id}"))
            .streaming(streaming)
            .code_wrap_key((wrap, turned.clone()))
            .code_wrap(move |index, _| wrap != turned.contains(&index))
            .code_frame_key(key)
            .code_frame(written.code_frame(id))
    }
}

impl<S> Clone for Written<S> {
    fn clone(&self) -> Self {
        Self {
            look: self.look.clone(),
            access: self.access,
            style: self.style.clone(),
            skills: self.skills.clone(),
            found: self.found.clone(),
        }
    }
}

impl<S: 'static> Written<S> {
    /// `tables` says whether they are set apart.
    fn markdown(&self, said: &str, tables: bool) -> Markdown {
        let theme = &self.look.theme;
        let (follow, dark, t) = (self.access.follow, theme.dark, theme.t);
        let writer = self
            .skills
            .as_ref()
            .map_or(Writer::Agent, |skills| Writer::User(skills.iter().map(|it| it.0.clone()).collect()));
        let transform = named::transform(writer, tables);
        let marks = self.found.as_ref().map(|(words, current)| {
            let found =
                markdown::find_with_transform(said, words, Case::Insensitive, Dialect::new(), &transform);
            let paint = if *current { Highlight::current() } else { Highlight::new() };
            found.into_iter().map(move |it| (it, paint.clone()))
        });
        let skills = self.skills.clone().unwrap_or_default();
        let mine = !skills.is_empty();
        let shown = Markdown::new(said)
            // The frame around the code has the look of the block.
            .style(self.style.clone().code_block(Color::TRANSPARENT, Color::TRANSPARENT))
            .input_transform(transform)
            .selectable(true)
            .scroll_wide(true)
            // Agents may quote anything, so nothing else opens.
            .link_targets(move |url| mentioned(url).is_some() || (mine && url.starts_with(SKILL)))
            .link_help(move |url| {
                let named = url.strip_prefix(SKILL)?;
                skills.iter().find(|it| it.0 == named).map(|it| it.1.clone()).filter(|it| !it.is_empty())
            })
            .link_style(move |url| {
                let ink = sign_ink(url, t.mention, t.skill)?;
                let look = Span::default().color(ink).weight(500.0).underline(Color::TRANSPARENT);
                Some((look, LinkPaint::new().color(ink)))
            })
            .on_inline_text(move |ctx, _| {
                let signs = ctx.links().iter().filter_map(|(from, _, url)| {
                    let ink = sign_ink(url, t.mention, t.skill)?;
                    let sign = match mentioned(url) {
                        Some(Link::File(place)) if place.path.ends_with(['/', '\\']) => (&icons::FOLDER, ink),
                        Some(Link::File(place)) => {
                            let sign = file_icon(&place.path);
                            (&sign.icon, sign.color(dark))
                        }
                        _ => (&icons::BOX, ink),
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
            .on_inline_text_key(dark)
            .on_link_key(0)
            .on_link_tx(move |state: &mut S, url, tx: &mut Tx| {
                if let Some(link) = mentioned(url) {
                    follow(state, link, tx);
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

    /// Says above the code what language it is, and has a way to copy it and to wrap its lines.
    fn code_frame(&self, id: &str) -> impl Fn(El, &CodeFrame<'_>) -> El + use<S> {
        let (look, write, turned) = (self.look.clone(), self.access.write, turned_of(id));
        let (id, own) = (id.to_owned(), self.clone());
        move |card, code| {
            if code.language == Some(TABLE) {
                return own.table(&id, code.index, code.source);
            }
            let (theme, texts) = (&look.theme, look.texts);
            let sign = language_icon(code.language.unwrap_or_default());
            let button = |glyph, name| {
                Button::sign(glyph, name).kind(Kind::GhostMuted).size(Size::Xs).sign_size(12.0).help(name)
            };
            let (key, source) = (format!("{turned}{}", code.index), code.source.to_owned());
            let wraps = if code.wrapped { texts.no_wrap_lines } else { texts.wrap_lines };
            let wrap = button(&icons::TEXT_WRAP, wraps).on(code.wrapped);
            let wrap = wrap.build(&look, move |state: &mut S| write(state).toggle(&key, false)).key("wrap");
            let copy = button(&icons::COPY, texts.copy_code);
            let copy = copy.build(&look, move |_: &mut S, tx: &mut Tx| tx.copy(source.clone())).key("copy");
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
                .child(wrap)
                .child(copy);
            // On a light ground the fill alone is hardly seen.
            let edge = if theme.dark { Color::TRANSPARENT } else { theme.t.border };
            col()
                .key(format!("code-{}", code.index))
                .w_full()
                .radius(8.0)
                .fill(theme.t.muted)
                .border(1.0, edge)
                .child(header)
                .child(card)
        }
    }
}

/// What the keys begin with under which code blocks are remembered whose lines wrap other than usual. The place of
/// the block follows.
pub(crate) fn turned_of(id: &str) -> String {
    format!("wrap-{id}-")
}

/// The key of the menu with the ways to copy a table.
fn table_key(id: &str, index: usize) -> String {
    format!("table-{id}-{index}")
}

/// Files and skills have a sign before their name and a colour of their own.
fn sign_ink(url: &str, mention: Color, skill: Color) -> Option<Color> {
    match mentioned(url) {
        Some(Link::File(_)) => Some(mention),
        Some(Link::Web(_)) => None,
        None => url.starts_with(SKILL).then_some(skill),
    }
}

/// Where a link of an agent leads.
fn mentioned(url: &str) -> Option<Link> {
    if is_web(url) { Some(Link::Web(url.into())) } else { Place::read(url).map(Link::File) }
}
