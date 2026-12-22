//! What others felt about something that was said.

use crucible_kit::Look;
use crucible_proto::{ReactionKind, Remark};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, TextStyle, icon, row, text};
use rune_kit::{Placement, Popover};

use super::On;
use crate::app::App;

fn picture(kind: ReactionKind) -> &'static str {
    match kind {
        ReactionKind::ThumbsUp => "\u{1f44d}",
        ReactionKind::ThumbsDown => "\u{1f44e}",
        ReactionKind::Laugh => "\u{1f604}",
        ReactionKind::Hooray => "\u{1f389}",
        ReactionKind::Confused => "\u{1f615}",
        ReactionKind::Heart => "\u{2764}\u{fe0f}",
        ReactionKind::Rocket => "\u{1f680}",
        ReactionKind::Eyes => "\u{1f440}",
    }
}

fn name(kind: ReactionKind, look: &Look) -> &'static str {
    let texts = look.texts;
    match kind {
        ReactionKind::ThumbsUp => texts.react_thumbs_up,
        ReactionKind::ThumbsDown => texts.react_thumbs_down,
        ReactionKind::Laugh => texts.react_laugh,
        ReactionKind::Hooray => texts.react_hooray,
        ReactionKind::Confused => texts.react_confused,
        ReactionKind::Heart => texts.react_heart,
        ReactionKind::Rocket => texts.react_rocket,
        ReactionKind::Eyes => texts.react_eyes,
    }
}

/// Which reactions a remark has, each to be joined, and one more to be given.
pub fn reactions(app: &App, on: On, it: &Remark, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    if it.reactions.is_empty() && !it.can_react {
        return None;
    }
    let t = &look.theme.t;
    let share = |color: Color, share: f32| color.alpha(color.a * share);
    let pill = |key: String, said: String| {
        row()
            .key(key)
            .h(size::TARGET)
            .min_w(28.0)
            .px(6.0)
            .gap(4.0)
            .center()
            .radius(size::TARGET / 2.0)
            .border(1.0, share(t.border, 0.7))
            .role("button")
            .label(said)
    };
    let live = |pill: El| {
        let pill = pill.cursor(Cursor::Pointer).focusable(true).focus_ring(2.0, 0.0, look.focus);
        pill.hover_border(share(t.primary, 0.6))
    };
    let react = |kind: ReactionKind, give: bool| {
        let id = it.id.clone();
        move |app: &mut App| {
            app.react(on, id.clone(), kind, give);
        }
    };
    let given = it.reactions.iter().filter(|it| it.count > 0).map(|given| {
        let (kind, mine) = (given.kind, given.mine);
        let ink = if mine { t.foreground } else { t.muted_foreground };
        let count = given.count.to_string();
        let words = format!("{}, {count}", name(kind, look));
        let pill = pill(format!("reaction-{kind:?}"), words.clone())
            .help(words)
            .a11y_selected(mine)
            .fill(if mine { share(t.primary, 0.1) } else { share(t.muted, 0.4) })
            .child(text(picture(kind)).key("picture").font(font::SMALL).a11y_hidden())
            .child(text(count).key("count").font(font::even(font::SMALL)).color(ink));
        let pill = if mine { pill.border(1.0, share(t.primary, 0.6)) } else { pill };
        if it.can_react { live(pill).on_press(react(kind, !mine)) } else { pill }
    });
    let given: Vec<El> = given.collect();
    let add = it.can_react.then(|| {
        let id = it.id.clone();
        let open = app.desk(on).reacting.as_ref() == Some(&it.id);
        let sign = icon(&icons::SMILE_PLUS, 14.0).color(t.muted_foreground).group_color(t.foreground);
        let trigger = live(pill("react".into(), look.texts.add_reaction.to_owned()))
            .hover_group()
            .child(sign.a11y_hidden())
            .on_press(move |app: &mut App| {
                app.desk_mut(on).reacting = if open { None } else { Some(id.clone()) };
            });
        let kinds = ReactionKind::ALL.into_iter().map(|kind| {
            let mine = it.reactions.iter().any(|it| it.kind == kind && it.mine);
            row()
                .key(format!("{kind:?}"))
                .size(28.0, 28.0)
                .center()
                .radius(6.0)
                .fill(if mine { share(t.primary, 0.1) } else { Color::TRANSPARENT })
                .hover(t.accent)
                .cursor(Cursor::Pointer)
                .role("button")
                .label(name(kind, look))
                .a11y_selected(mine)
                .focusable(true)
                .focus_ring(2.0, -2.0, look.focus)
                .child(text(picture(kind)).font(TextStyle::new(16.0, 400.0).lh(24.0)).a11y_hidden())
                .on_press(react(kind, !mine))
        });
        let popover = Popover::new(format!("react-{}", it.id))
            .trigger(trigger)
            .label(look.texts.add_reaction)
            .open(open)
            .on_close(move |app: &mut App| app.desk_mut(on).reacting = None)
            .close_on_escape(true)
            .placement(Placement::TopStart)
            .padding(4.0);
        let popover = if open { popover.child(row().key("kinds").gap(2.0).children(kinds)) } else { popover };
        popover.build(&look.theme.kit, layer)
    });
    Some(row().key("reactions").gap(4.0).center_y().flex_wrap().justify_end().children(given).children(add))
}
