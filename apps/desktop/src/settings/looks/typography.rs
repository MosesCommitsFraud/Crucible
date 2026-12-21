//! What the window is written in: a font and a size for each kind of text, with something written in them below.

use crucible_kit::{Look, field};
use crucible_theme::{font, icons, size};
use rune::text::{InstalledFamily, installed_families};
use rune::{El, Family, Tx, col, icon, row, text};
use rune_kit::{Combobox, ComboboxOption, Placement, TextArea, TextAreaMetrics};

use super::fold::fold;
use crate::app::App;
use crate::settings::lines::{FIELD, Pick, line_with, put_back};
use crate::settings::{Settings, setting};
use crate::typefaces::{Slot, Typeface, lasting};

/// How wide the field for a size and the list of fonts are.
const SIZE: f32 = 88.0;
const LIST: f32 = 288.0;
/// What stands in the list for the usual font.
const USUAL: &str = "";

pub fn rows(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (texts, now, usual) = (look.texts, app.settings, Settings::default());
    let slots: &[Slot] = if now.fonts_apart { &Slot::ALL } else { &[Slot::Interface, Slot::Code] };
    let fonts = slots.iter().map(|it| typeface(app, *it, look, layer)).collect::<Vec<_>>();
    let on_off = |key, (name, detail), on: bool, usual: bool, choose| {
        let state = (Some(on.into()), Some(usual.into()));
        setting(look, key, name, Some(detail), &[texts.off, texts.on], state, choose)
    };
    let wrap =
        on_off("wrap", (texts.word_wrap, texts.word_wrap_detail), now.wrap, usual.wrap, |app, at, _| {
            app.wrap_lines(at == 1);
        });
    let apart = on_off(
        "apart",
        (texts.separate_fonts, texts.separate_fonts_detail),
        now.fonts_apart,
        usual.fonts_apart,
        |app, at, _| app.settings.fonts_apart = at == 1,
    );
    let ligatures = on_off(
        "ligatures",
        (texts.ligatures, texts.ligatures_detail),
        now.ligatures,
        usual.ligatures,
        |app, at, _| app.settings.ligatures = at == 1,
    );
    // Only macOS makes letters bolder than they are drawn.
    let smoothing = cfg!(target_os = "macos").then(|| {
        on_off(
            "smoothing",
            (texts.font_smoothing, texts.font_smoothing_detail),
            now.thin_letters,
            usual.thin_letters,
            |app, at, tx| {
                app.settings.thin_letters = at == 1;
                app.apply_typefaces(tx);
            },
        )
    });
    let more = [apart].into_iter().chain(smoothing).chain([ligatures]).collect();
    let more = fold(app, look, more, |it| &mut it.fonts);
    fonts.into_iter().chain([wrap, more]).collect()
}

fn typeface(app: &App, slot: Slot, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let apart = app.settings.fonts_apart;
    let (key, sized, name, detail) = match slot {
        Slot::Interface => ("font", "font-size", texts.font_interface, texts.font_interface_detail),
        Slot::Prompt => ("prompt-font", "prompt-size", texts.font_prompt, texts.font_prompt_detail),
        Slot::Code if apart => ("code-font", "code-size", texts.font_code, texts.font_code_detail),
        Slot::Code => ("code-font", "code-size", texts.font_mono, texts.font_mono_detail),
        Slot::Terminal => ("terminal-font", "terminal-size", texts.font_terminal, texts.font_terminal_detail),
    };
    let points = app.settings.type_size(slot);
    let usual = Settings::default().type_size(slot);
    let changed = app.settings.typeface(slot).0.is_some() || points != usual;
    let reset = changed.then(|| {
        put_back(look, move |app, tx| {
            app.settings.set_type_size(slot, usual);
            app.choose_typeface(slot, Typeface::default(), tx);
        })
    });
    let family = families(app, slot, (key, name), look, layer);
    // The interface gets larger as a whole.
    let sizes = (slot != Slot::Interface).then(|| {
        let (least, most) = slot.sizes();
        let sizes: Vec<_> = (least..=most).map(|it| format!("{it} px")).collect();
        let sizes: Vec<_> = sizes.iter().map(String::as_str).collect();
        let chosen = points.checked_sub(least).map(usize::from);
        let name = texts.font_size_of.replace("{}", name);
        let size = Pick {
            key: sized,
            name: &name,
            detail: None,
            choices: &sizes,
            chosen,
            usual: 0,
            wide: SIZE,
            picture: None,
        };
        size.field(app, look, layer, move |app, at, _| {
            app.settings.set_type_size(slot, least + at as u16);
        })
    });
    let control = row().key("control").gap(8.0).center_y().child(family).children(sizes);
    let samples = match slot {
        Slot::Interface if apart => vec![],
        Slot::Interface | Slot::Prompt => vec![prompt(app, look)],
        Slot::Code if apart => vec![changes(app, look)],
        Slot::Code => vec![changes(app, look), terminal(app, look)],
        Slot::Terminal => vec![terminal(app, look)],
    };
    let line = line_with(look, name, Some(detail), reset).key("line").child(control);
    let samples = (!samples.is_empty()).then(|| {
        col().key("samples").w_full().px(16.0).pb(20.0).gap(8.0).children(samples.into_iter().flatten())
    });
    col().key(key).w_full().child(line).children(samples)
}

/// The font as a field that opens the list of all of them, each written in itself.
fn families(
    app: &App,
    slot: Slot,
    (key, name): (&'static str, &str),
    look: &Look,
    layer: &mut Vec<El>,
) -> El {
    let (t, texts, usual) = (&look.theme.t, look.texts, app.usual_typeface(slot));
    let mut options = vec![ComboboxOption::new(USUAL, usual)];
    let fits = |it: &&InstalledFamily| !slot.is_code() || it.monospace();
    let installed = installed_families().iter().filter(fits);
    options.extend(installed.map(|it| ComboboxOption::new(it.name(), it.name())));
    let chosen = app.settings.typeface(slot).0;
    let held = &app.typefaces.open[slot as usize];
    let (ink, faint) = (t.foreground, t.muted_foreground);
    let state: fn(&mut App) -> &mut rune_kit::ComboboxState = match slot {
        Slot::Interface => |app| &mut app.typefaces.open[Slot::Interface as usize],
        Slot::Prompt => |app| &mut app.typefaces.open[Slot::Prompt as usize],
        Slot::Code => |app| &mut app.typefaces.open[Slot::Code as usize],
        Slot::Terminal => |app| &mut app.typefaces.open[Slot::Terminal as usize],
    };
    Combobox::new(format!("{key}-family"), held, &options, state)
        .label(texts.font_family_of.replace("{}", name))
        .current(Some(chosen.unwrap_or(USUAL)))
        .search_placeholder(texts.search_fonts)
        .empty_message(texts.no_fonts_found)
        .width(LIST)
        .placement(Placement::BottomEnd)
        .show_check(false)
        .trigger(field(look, app.typeface(slot), FIELD, held.is_open()))
        .render_option(move |option, on| {
            let is_usual = option.id == USUAL;
            let name = if is_usual { usual } else { lasting(&option.id) };
            let words = text(name).font(font::UI.family(Family::Named(name))).color(ink).truncate().shrink();
            let mark = is_usual
                .then(|| text(texts.font_usual).font(font::TINY.lh(20.0)).color(faint.alpha(faint.a * 0.6)));
            let check = on.then(|| icon(&icons::CHECK, 14.0).color(faint).a11y_hidden());
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(row().grow(1.0).min_w(0.0).child(words))
                .children(mark)
                .children(check)
        })
        .on_choose(move |app: &mut App, id, tx: &mut Tx| {
            app.choose_typeface(slot, Typeface((id != USUAL).then(|| lasting(id))), tx);
        })
        .build(&look.theme.kit, layer)
}

/// A field like the one for messages, to try the font in.
fn prompt(app: &App, look: &Look) -> Option<El> {
    let t = &look.theme.t;
    let mut kit = look.theme.kit.clone();
    kit.metrics.text_area = Some(TextAreaMetrics { style: look.theme.fonts.prompt, padding: 0.0 });
    let words = TextArea::new(&app.typefaces.prompt)
        .plain()
        .label(look.texts.font_prompt_sample)
        .auto_grow(1, 6)
        .width(None)
        .on_edit(|app: &mut App| &mut app.typefaces.prompt)
        .build(&kit);
    Some(sample(look, "prompt").fill(t.background).px(12.0).py(8.0).child(words))
}

fn changes(app: &App, look: &Look) -> Option<El> {
    let shown =
        crucible_diff::still(app, look, |app| &app.typefaces.changes, |app| &mut app.typefaces.changes);
    Some(sample(look, "changes").child(shown))
}

fn terminal(app: &App, look: &Look) -> Option<El> {
    let shown = crucible_terminal::still(&app.typefaces.terminal, look)?;
    let ground = sample(look, "terminal").fill(look.theme.t.terminal).px(12.0).py(8.0);
    Some(ground.child(shown).label(look.texts.font_terminal_sample))
}

fn sample(look: &Look, key: &str) -> El {
    let t = &look.theme.t;
    let round = size::CARD_RADIUS - 4.0;
    col().key(key.to_owned()).w_full().radius(round).clip_rounded(round).border(1.0, t.border)
}
