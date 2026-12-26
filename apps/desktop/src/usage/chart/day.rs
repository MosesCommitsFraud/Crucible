//! What an hour or a day of the chart says under the pointer: what it cost, for which agents and models, and what
//! kinds of tokens that was.

use crucible_kit::Look;
use crucible_theme::{font, size};
use rune::{Align, Color, El, Shadow, Side, col, row, text};

use crate::app::App;
use crate::emblem;
use crate::usage::causes::{self, By};
use crate::usage::figures::{count, money};
use crate::usage::overview::{active, provider_name, token_kinds};
use crate::usage::sums::{Sum, Used, caused};
use crate::usage::{Cause, Measure};

const WIDE: f32 = 288.0;
/// How far it stands from the line at the pointer.
const APART: f32 = 10.0;
const LINE: f32 = 16.0;
/// How many models are named before the rest is counted.
const MODELS: usize = 5;
/// The columns behind a name.
const COST: f32 = 56.0;
const TOKENS: f32 = 56.0;

/// Beside the line at the pointer, which has the key `mark`, on the `side` with more room.
pub fn card(app: &App, used: &[Used], when: String, (mark, side): (String, Side), look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let small = |words: String, color| text(words).font(font::even(font::SMALL)).color(color);
    let total = Sum::of(used);
    let cost =
        |sum: &Sum| if sum.unknown_cost() { texts.price_unknown.into() } else { money(sum.cost, texts) };
    let tokens = |sum: &Sum| count(sum.tokens(), texts);
    let line = |key: String, provider: &str, name: String, sum: &Sum| {
        let end = |said: String, wide: f32, color| row().min_w(wide).justify_end().child(small(said, color));
        row()
            .key(key)
            .w_full()
            .h(LINE)
            .gap(6.0)
            .center_y()
            .child(emblem::agent(provider, look, 12.0))
            .child(text(name).font(font::SMALL).color(t.foreground).truncate().w(0.0).grow(1.0))
            .child(end(cost(sum), COST, t.foreground))
            .child(end(tokens(sum), TOKENS, t.muted_foreground))
    };
    let head = col().key("head").w_full().child(small(when, t.muted_foreground).h(LINE)).child(
        row()
            .key("total")
            .gap(6.0)
            .items_end()
            .child(text(cost(&total)).font(font::even(font::UI)).color(t.foreground))
            .child(small(texts.goal_tokens.replacen("{}", &tokens(&total), 1), t.muted_foreground)),
    );
    let mut parts = vec![head];
    let part = |key: &str, lines: Vec<El>| {
        let it = col().key(key.to_owned()).w_full().pt(6.0).border_sides([1.0, 0.0, 0.0, 0.0], t.border);
        it.children(lines)
    };
    if total.tokens() == 0 && total.cost == 0.0 {
        parts.push(small(texts.no_activity.to_owned(), t.muted_foreground).key("none"));
    } else {
        let mut agents = active(used);
        agents.sort_by(|one, other| other.1.cost.total_cmp(&one.1.cost));
        let agents =
            agents.iter().map(|(it, sum)| line(format!("of-{it}"), it, provider_name(it, look), sum));
        parts.push(part("agents", agents.collect()));
        let kinds: Vec<_> = token_kinds(&total, texts).into_iter().filter(|it| it.0 > 0.0).collect();
        let kinds = kinds.into_iter().enumerate().map(|(at, (amount, name, _))| {
            let said = small(count(amount as u64, texts), t.muted_foreground);
            let name = small(name.to_owned(), t.muted_foreground).truncate().w(0.0).grow(1.0);
            row().key(format!("kind-{at}")).w_full().h(LINE).gap(6.0).center_y().child(name).child(said)
        });
        parts.push(part("kinds", kinds.collect()));
        let models = caused(used, Measure::Cost, |it| causes::of(app, it, Cause::Model, texts));
        let more = models.len().saturating_sub(MODELS);
        let named = models.iter().take(MODELS).enumerate().filter_map(|(at, (by, sum))| match by {
            By::Model(provider, name) => Some(line(format!("model-{at}"), provider, name.clone(), sum)),
            _ => None,
        });
        let more = (more > 0).then(|| {
            small(texts.and_more.replacen("{}", &more.to_string(), 1), t.muted_foreground).key("more").h(LINE)
        });
        parts.push(part("models", named.chain(more).collect()));
    }
    col()
        .key("told")
        // What is too high for the chart goes up over what stands above it.
        .anchored(mark, side, Align::End, APART)
        .w(WIDE)
        .px(11.0)
        .py(8.0)
        .gap(6.0)
        .radius(size::CARD_RADIUS)
        .fill(t.popover)
        .backdrop_blur(12.0)
        .border(1.0, t.border.alpha(t.border.a * 0.5))
        .box_shadow(Shadow {
            y: 10.0,
            blur: 15.0,
            spread: -3.0,
            color: Color::BLACK.alpha(0.1),
            ..Shadow::default()
        })
        // Otherwise its size springs, and words that are new or on their way out stand outside it for a moment.
        .instant_changes()
        .inert()
        .children(parts)
}
