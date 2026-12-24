//! The windows of an agent that stay in sight below the one that runs out first, and the menu they are chosen in.

use rune_kit::{MenuItem, context_menu};

use super::*;

/// What a window is called in what is kept, whatever the language.
fn key(provider: &str, limit: &Limit) -> String {
    format!("{provider}:{}", limit.window)
}

pub(super) fn is_shown(app: &App, provider: &str, pool: &Pool) -> bool {
    let shown = &app.spending.shown.windows;
    !shown.is_empty() && pool.members.iter().any(|it| shown.contains(&key(provider, it.1)))
}

/// Opens the menu with the other button, where there are `several` windows.
pub(super) fn offered(meter: El, provider: &str, several: bool) -> El {
    let provider = provider.to_owned();
    if !several {
        return meter;
    }
    meter.on_secondary_press(move |app: &mut App, at: PointerPress, _: &mut Tx| {
        app.spending.also = Some((provider.clone(), at));
    })
}

pub(super) fn menu(
    app: &App,
    provider: &str,
    pools: &[Pool],
    first: usize,
    look: &Look,
    layer: &mut Vec<El>,
) {
    let Some((_, at)) = app.spending.also.as_ref().filter(|it| it.0 == provider) else { return };
    let texts = look.texts;
    let menu = context_menu("usage-also", el(), Some(*at))
        .label(texts.also_show)
        .on_close(|app: &mut App| app.spending.also = None)
        .group_label(texts.also_show);
    let others = pools.iter().enumerate().filter(|it| it.0 != first);
    let menu = others.fold(menu, |menu, (at, pool)| {
        let on = is_shown(app, provider, pool);
        let keys: Vec<_> = pool.members.iter().map(|it| key(provider, it.1)).collect();
        let choice =
            MenuItem::new(pool.name.clone()).key(format!("window-{at}")).checked(on).close_on_select(false);
        menu.item(choice.on_select(move |app: &mut App| {
            let shown = &mut app.spending.shown.windows;
            if on {
                shown.retain(|it| !keys.contains(it));
            } else {
                shown.extend(keys.iter().cloned());
            }
        }))
    });
    menu.build_overlay(&look.theme.kit, layer);
}
