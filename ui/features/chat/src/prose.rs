//! Text with Markdown, as both sides write it.

use crucible_kit::{Button, Kind, Link, Look, Place, Size, is_web};
use crucible_theme::{file_icon, icons, language_icon};
use rune::{Color, El, InlineBox, LinkPaint, Span, Tx, col, icon, row, spacer};
use rune_kit::markdown::{CodeFrame, InlineDecorations};
use rune_kit::{Markdown, MarkdownStyle};

use crate::view::Rows;
use crate::{Access, Chat};

/// Above the words of a code block, whose own padding comes on top of it.
const CODE_HEADER: f32 = 30.6;
/// Between the sign of a file and its name.
const SIGN_GAP: f32 = 2.8;

/// What an agent wrote outside of the conversation. The `id` tells it from others.
pub fn prose<S: 'static>(chat: &Chat, look: &Look, access: Access<S>, id: &str, said: &str) -> Markdown {
    Rows { chat, look, wide: 0.0, now: 0, access }.prose(id, said, false, look.theme.markdown())
}

impl<S: 'static> Rows<'_, S> {
    pub(crate) fn prose(&self, id: &str, said: &str, streaming: bool, style: MarkdownStyle) -> Markdown {
        let theme = &self.look.theme;
        let (follow, dark, mention) = (self.access.follow, theme.dark, theme.t.mention);
        let (wrap, turned) = (self.look.wrap, self.chat.turned(id));
        let frame = self.code_frame(id);
        Markdown::new(said)
            .key(format!("md-{id}"))
            // The frame around the code has the look of the block.
            .style(style.code_block(Color::TRANSPARENT, Color::TRANSPARENT))
            .streaming(streaming)
            .selectable(true)
            .scroll_wide(true)
            // Agents may quote anything, so nothing else opens.
            .link_targets(|url| mentioned(url).is_some())
            .code_link(mention, |code| Place::read(code).map(|_| code.to_owned()))
            .link_style(move |url| {
                let Link::File(_) = mentioned(url)? else { return None };
                let look = Span::default().color(mention).weight(500.0).underline(Color::TRANSPARENT);
                Some((look, LinkPaint::new().color(mention)))
            })
            .on_inline_text(move |ctx, _| {
                let files = ctx.links().iter().filter_map(|(from, _, url)| match mentioned(url)? {
                    Link::File(place) => Some((*from, place.path)),
                    Link::Web(_) => None,
                });
                files.fold(InlineDecorations::new(), |all, (from, path)| {
                    let side = ctx.font().size;
                    let sign = file_icon(&path);
                    let sign = icon(&sign.icon, side).color(sign.color(dark)).a11y_hidden();
                    let slot =
                        InlineBox::new(side + SIGN_GAP, side).baseline(side * 0.83).keep_with_next(true);
                    all.with_box_at(from, slot, row().w(side + SIGN_GAP).child(sign))
                })
            })
            .on_inline_text_key(dark)
            .code_wrap_key((wrap, turned.clone()))
            .code_wrap(move |index, _| wrap != turned.contains(&index))
            .code_frame_key((dark, id.to_owned()))
            .code_frame(frame)
            .on_link_key(0)
            .on_link_tx(move |state: &mut S, url, tx: &mut Tx| {
                if let Some(link) = mentioned(url) {
                    follow(state, link, tx);
                }
            })
    }

    /// Says above the code what language it is, and has a way to copy it and to wrap its lines.
    fn code_frame(&self, id: &str) -> impl Fn(El, &CodeFrame<'_>) -> El + use<S> {
        let (look, write, turned) = (self.look.clone(), self.access.write, turned_of(id));
        move |card, code| {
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

/// Where a link of an agent leads.
fn mentioned(url: &str) -> Option<Link> {
    if is_web(url) { Some(Link::Web(url.into())) } else { Place::read(url).map(Link::File) }
}
