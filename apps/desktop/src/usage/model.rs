//! One model in a window of its own: what it cost, over the time and by the kinds of its tokens.

use crucible_kit::{Button, Kind, Look};
use crucible_theme::{font, icons, size};
use rune::{El, TextStyle, col, row, spacer, text};
use rune_kit::Dialog;

use super::causes::{By, of};
use super::figures::{Slots, count, money, share};
use super::overview::{kinds_of, provider_name, speeds};
use super::sums::{Sum, Used};
use super::{Cause, Measure, chart};
use crate::app::App;
use crate::emblem;

const WIDE: f32 = 768.0;
const VALUE: TextStyle = TextStyle::new(24.0, 600.0).lh(32.0);

pub fn dialog(app: &App, used: &[Used], slots: &Slots, measure: Measure, look: &Look, layer: &mut Vec<El>) {
    let Some(by @ By::Model(provider, model)) = &app.spending.open else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    let own: Vec<_> = used.iter().filter(|it| of(app, it, Cause::Model, texts) == *by).copied().collect();
    let (sum, all) = (Sum::of(&own), Sum::of(used));
    let unknown = sum.unknown_cost();
    let priced = sum.tokens() - sum.unpriced_tokens;
    let input = sum.input + sum.cache_read + sum.cache_write;
    let stats = [
        Some((texts.cost, if unknown { texts.price_unknown.to_owned() } else { money(sum.cost, texts) })),
        Some((texts.tokens, count(sum.tokens(), texts))),
        (priced > 0 && !unknown).then(|| (texts.per_million, money(sum.cost / priced as f64 * 1e6, texts))),
        (input > 0).then(|| (texts.cache_hit, share(sum.cache_read as f64 / input as f64, texts))),
    ];
    let stats = stats.into_iter().flatten().enumerate().map(|(at, (name, value))| {
        col()
            .key(format!("stat-{at}"))
            .w(0.0)
            .grow(1.0)
            .gap(2.0)
            .child(text(name).font(font::SMALL).color(t.muted_foreground))
            .child(text(value).font(font::even(VALUE)).color(t.foreground))
    });
    let about = match all.cost {
        whole if !unknown && whole > 0.0 => {
            let part = texts.of_cost.replacen("{}", &share(sum.cost / whole, texts), 1);
            format!("{} · {part}", provider_name(provider, look))
        }
        _ => provider_name(provider, look),
    };
    // What has no price is unknown and not nothing, so its curve shows tokens.
    let measure = if unknown { Measure::Tokens } else { measure };
    let types = [(!unknown).then_some(Measure::Cost), Some(Measure::Tokens)];
    let types =
        types.into_iter().flatten().enumerate().filter_map(|(at, it)| {
            Some(kinds_of(&sum, it, look)?.key(format!("kinds-{at}")).w(0.0).grow(1.0))
        });
    // Below the first of the others.
    let speeds = speeds(&sum, look).map(|it| {
        let other = col().key("other").w(0.0).grow(1.0);
        row().key("speed").w_full().gap(40.0).child(it.w(0.0).grow(1.0)).child(other)
    });
    let without = (sum.unpriced_tokens > 0).then(|| {
        let words = texts.tokens_without_price.replacen("{}", &count(sum.unpriced_tokens, texts), 1);
        let words = text(words).key("without").font(font::SMALL).color(t.muted_foreground);
        let model = model.clone();
        let price = Button::new(texts.set_price).kind(Kind::Main).build(look, move |app: &mut App| {
            app.spending.open = None;
            app.edit_prices(Some(model.clone()));
        });
        row()
            .key("unpriced")
            .w_full()
            .gap(8.0)
            .center_y()
            .child(words.wrap().w(0.0).grow(1.0))
            .child(price.key("set-price"))
    });
    let close = Button::sign(&icons::X, texts.close)
        .kind(Kind::GhostMuted)
        .build(look, |app: &mut App| app.spending.open = None)
        .key("close");
    let body = col()
        .key("model")
        .w_full()
        .gap(32.0)
        .child(
            col()
                .key("name")
                .w_full()
                .gap(8.0)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(emblem::agent(provider, look, 20.0))
                        .child(
                            text(model.clone()).font(font::HEADLINE).color(t.foreground).truncate().shrink(),
                        )
                        .child(spacer())
                        .child(close),
                )
                .child(text(about).font(font::UI).color(t.muted_foreground)),
        )
        .child(row().key("stats").w_full().gap(24.0).children(stats))
        .child(chart::chart(app, "model-chart", &own, &[provider.as_str()], slots, measure, look, layer))
        .child(row().key("types").w_full().gap(40.0).items_start().children(types))
        .children(speeds)
        .children(without);
    let dialog = Dialog::new("usage-model", model)
        .header(false)
        .layer_margin(size::DIALOG_MARGIN)
        .open(true)
        .width(WIDE)
        .fit()
        .body_padded(true)
        .on_close(|app: &mut App| app.spending.open = None)
        .child(body);
    crate::sheet::over(dialog, look, layer);
}
