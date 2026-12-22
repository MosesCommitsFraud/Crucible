//! What agents may do in the browser, where links open, what the address bar searches and how a new tab looks.

use crucible_kit::{Look, Size as High, ground, well};
use crucible_theme::font;
use rune::{El, Tx, row, text};
use rune_kit::{ControlSize, Switch, TextInput};

use super::diffs::FIELD;
use super::lines::{Pick, held, line_with, put_back};
use super::looks::fold::fold;
use super::scope::{Origin, sentence};
use super::{group, setting};
use crate::app::App;
use crate::browser::size::{Side, Size};
use crate::browser::wishes::{Engine, Search, Wishes};
use crate::browser::{DeviceMenu, ZOOMS, device_name, side_field, turn_button};

mod profiles;
pub use profiles::{Clearing, Written as ProfilesWritten};

/// The group of tools that agents use the browser with, and the one that lends them the user's logins there.
const BROWSER: &str = "browser";
const LOGINS: &str = "browser-logins";
/// How wide the field for an address of a search is.
const SEARCH: f32 = 256.0;

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    // What a project cannot do differently is only shown there.
    let fixed = &Look { fixed: app.scope().map(|_| texts.set_for_all), ..look.clone() };
    let access = vec![may_browse(app, look, layer), logins(app, fixed)];
    let mut browsing = vec![
        profiles::row_of(app, look, layer),
        links(app, fixed, layer),
        floats(app, fixed),
        engine(app, fixed, layer),
    ];
    if app.settings.browsing.engine == Engine::Own {
        browsing.push(search(app, fixed));
    }
    let more = vec![size(app, fixed, layer), zoom(app, fixed, layer), colors(app, fixed, layer)];
    browsing.push(fold(app, look, more, |it| &mut it.browser));
    vec![
        sentence(app, look, layer),
        group(look, "access", Some(texts.browser_access), access),
        group(look, "browsing", Some(texts.browsing), browsing),
        group(look, "recordings", Some(texts.browser_videos), videos(app, fixed, layer)),
    ]
}

impl App {
    fn group_on(&self, group: &str) -> bool {
        self.machine.groups_off.as_ref().is_some_and(|off| !off.iter().any(|it| it == group))
    }

    /// Whether agents may use the browser of a project.
    pub fn agents_browse(&self, project: Option<crucible_proto::ProjectId>) -> bool {
        let own = project.and_then(|it| self.state.defaults.projects.get(&it)).and_then(|it| it.browser);
        own.unwrap_or_else(|| self.group_on(BROWSER))
    }
}

fn may_browse(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let words = |on: bool| if on { texts.on } else { texts.off }.to_owned();
    let (own, scoped) = (app.own_start().and_then(|it| it.browser), app.scope().is_some());
    let all = app.group_on(BROWSER);
    let on = app.agents_browse(app.scope());
    let origin = Origin {
        key: "origin-browser",
        own: own.map(words),
        all: all.then(|| words(true)),
        usual: words(false),
        others: app.others_say(&app.state.defaults.projects, |it| it.browser.map(words)),
        clear: |app| app.set_defaults(|it| it.projects.values_mut().for_each(|it| it.browser = None)),
    };
    let set = if scoped { own.is_some() } else { all };
    let reset = set.then(|| {
        put_back(look, move |app, _| {
            if scoped {
                app.change_start(|it| it.browser = None);
            } else {
                app.switch_tool_group(BROWSER, false);
            }
        })
    });
    let signs = row().key("signs").gap(6.0).center_y().child(origin.sign(app, look, layer)).children(reset);
    let detail = if scoped { texts.browser_access_here } else { texts.browser_access_detail };
    let switch = Switch::new(on)
        .key("choice")
        .label(texts.browser_agents)
        .hide_label()
        .control_size(ControlSize::Regular)
        .on_toggle(move |app: &mut App| {
            if app.scope().is_some() {
                app.change_start(|it| it.browser = Some(!on));
            } else {
                app.switch_tool_group(BROWSER, !on);
            }
        })
        .build(&look.theme.kit)
        .min_h(crucible_theme::size::TARGET)
        .center_y();
    // Until the daemon said what is on, nothing can be switched.
    let switch = if app.machine.groups_off.is_some() { switch } else { switch.opacity(0.5).inert() };
    line_with(look, texts.browser_agents, Some(detail), Some(signs))
        .key("agents")
        .hover_group()
        .child(row().key("held").child(switch))
}

fn logins(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let row = setting(
        look,
        "logins",
        texts.tools_browser_logins,
        Some(texts.tools_browser_logins_detail),
        &[texts.off, texts.on],
        (Some(app.group_on(LOGINS).into()), Some(0)),
        |app, at, _| app.switch_tool_group(LOGINS, at == 1),
    );
    if app.machine.groups_off.is_some() { row } else { row.opacity(0.5).inert() }
}

fn links(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let links = Pick {
        key: "open-links",
        name: texts.browser_links,
        detail: Some(texts.browser_links_detail),
        choices: &[texts.browser_links_system, "Crucible"],
        chosen: Some(app.settings.browsing.links_inside.into()),
        usual: 0,
        wide: FIELD,
        picture: None,
    };
    links.build(app, look, layer, |app, at, _| app.settings.browsing.links_inside = at == 1)
}

fn floats(app: &App, look: &Look) -> El {
    let texts = look.texts;
    setting(
        look,
        "floats",
        texts.browser_floats,
        Some(texts.browser_floats_detail),
        &[texts.off, texts.on],
        (Some(app.settings.browsing.floats.into()), Some(1)),
        |app, at, _| app.settings.browsing.floats = at == 1,
    )
}

fn videos(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (texts, now) = (look.texts, app.state.defaults.videos);
    let rate = Pick {
        key: "video-rate",
        name: texts.browser_video_rate,
        detail: Some(texts.browser_video_rate_detail),
        choices: &["30 fps", "60 fps"],
        chosen: Some(now.smooth.into()),
        usual: 0,
        wide: FIELD,
        picture: None,
    };
    let rate = rate.build(app, look, layer, |app, at, _| app.set_defaults(|it| it.videos.smooth = at == 1));
    let shown = [texts.off, texts.on];
    let keys = setting(
        look,
        "video-keys",
        texts.browser_video_keys,
        Some(texts.browser_video_keys_detail),
        &shown,
        (Some(now.keys.into()), Some(0)),
        |app, at, _| app.set_defaults(|it| it.videos.keys = at == 1),
    );
    let presses = setting(
        look,
        "video-presses",
        texts.browser_video_presses,
        Some(texts.browser_video_presses_detail),
        &shown,
        (Some(now.presses.into()), Some(0)),
        |app, at, _| app.set_defaults(|it| it.videos.presses = at == 1),
    );
    vec![rate, keys, presses]
}

fn engine(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (texts, now) = (look.texts, app.settings.browsing);
    let names = Engine::ALL.map(|it| it.name().unwrap_or(texts.browser_engine_own));
    let pick = Pick {
        key: "engine",
        name: texts.browser_engine,
        detail: None,
        choices: &names,
        chosen: Engine::ALL.iter().position(|it| *it == now.engine),
        usual: 0,
        wide: FIELD,
        picture: None,
    };
    let changed = now.engine != Engine::default() || now.search != Search::default();
    let reset = changed.then(|| {
        put_back(look, |app, _| {
            let usual = Wishes::default();
            (app.settings.browsing.engine, app.settings.browsing.search) = (usual.engine, usual.search);
            app.write_browser_wishes();
        })
    });
    let field = pick.field(app, look, layer, |app: &mut App, at, _| {
        app.settings.browsing.engine = Engine::ALL.get(at).copied().unwrap_or_default();
    });
    line_with(look, texts.browser_engine, Some(texts.browser_engine_detail), reset)
        .key("engine")
        .child(held(look, field))
}

fn search(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let mut detail = texts.browser_search_detail.to_owned();
    if !app.settings.browsing.search.works() {
        detail = format!("{detail}\n{}", texts.browser_search_wrong);
    }
    let field = TextInput::new(&app.browser_written.search)
        .label(texts.browser_search)
        .placeholder("https://example.com/search?q=%s")
        .on_edit(|app: &mut App| &mut app.browser_written.search)
        .on_submit(|app: &mut App, _| app.keep_search())
        .build(&look.theme.kit)
        .key("written")
        .w(SEARCH)
        .h(28.0)
        .fill(ground(look))
        .border(1.0, look.theme.t.input);
    let field =
        row().key("field").child(field).on_focus_within_change(|app: &mut App, within, _: &mut Tx| {
            if !within {
                app.keep_search();
            }
        });
    line_with(look, texts.browser_search, Some(&detail), None).key("search").child(held(look, field))
}

fn size(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let now = app.settings.browsing.size;
    let reset = now.map(|_| put_back(look, |app, _| app.settings.browsing.size = None));
    let state = &app.browser_written.devices;
    let shown = now.map_or(texts.browser_fill, |it| device_name(it, look));
    let trigger = crucible_kit::field_after(look, None, shown, super::lines::FIELD, state.is_open());
    let menu = DeviceMenu { key: "wished-device", label: texts.browser_new_size, chosen: now, fills: true };
    let device = menu.build(
        trigger,
        state,
        |app| &mut app.browser_written.devices,
        |app, size| app.settings.browsing.size = size,
        look,
        layer,
    );
    let sides = now.map(|size| {
        let field = |key: &str, name: &str, side: Side| {
            let edit: fn(&mut App) -> &mut rune::TextEdit = match side {
                Side::Width => |app| app.write_wished_side(Side::Width),
                Side::Height => |app| app.write_wished_side(Side::Height),
            };
            let written = app.wished_side(side, size);
            let field =
                side_field(name, &written, 80.0, look, edit, App::take_wished_side).key(key.to_owned());
            well(look).key(format!("{key}-well")).child(field)
        };
        let turn = turn_button(size, High::Sm, look, |app| {
            app.settings.browsing.size = app.settings.browsing.size.map(Size::turned);
        });
        row()
            .key("sides")
            .gap(4.0)
            .center_y()
            .child(field("width", texts.browser_page_width, Side::Width))
            .child(text("×").key("times").font(font::SMALL).color(t.muted_foreground).a11y_hidden())
            .child(field("height", texts.browser_page_height, Side::Height))
            .child(turn)
    });
    let control =
        row().key("fields").gap(8.0).center_y().flex_wrap().justify_end().child(device).children(sides);
    line_with(look, texts.browser_new_size, Some(texts.browser_new_size_detail), reset)
        .key("size")
        .child(held(look, control))
}

fn zoom(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let names = ZOOMS.map(|it| format!("{it}%"));
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let place = |zoom: u16| ZOOMS.iter().position(|it| *it == zoom);
    let zoom = Pick {
        key: "new-zoom",
        name: texts.browser_new_zoom,
        detail: Some(texts.browser_new_zoom_detail),
        choices: &names,
        chosen: place(app.settings.browsing.view().zoom),
        usual: place(Wishes::default().zoom).unwrap_or_default(),
        wide: FIELD,
        picture: None,
    };
    zoom.build(app, look, layer, |app, at, _| {
        app.settings.browsing.zoom = ZOOMS.get(at).copied().unwrap_or(100);
    })
}

fn colors(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    const COLORS: [Option<bool>; 3] = [None, Some(false), Some(true)];
    let texts = look.texts;
    let colors = Pick {
        key: "new-colors",
        name: texts.browser_new_colors,
        detail: Some(texts.browser_new_colors_detail),
        choices: &[texts.system, texts.light, texts.dark],
        chosen: COLORS.iter().position(|it| *it == app.settings.browsing.dark),
        usual: 0,
        wide: FIELD,
        picture: None,
    };
    colors.build(app, look, layer, |app, at, _| {
        app.settings.browsing.dark = COLORS.get(at).copied().flatten();
    })
}
