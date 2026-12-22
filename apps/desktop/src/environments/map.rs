//! The computers as a map: this window at the left, and a line to each of them that says how it is reached. Its
//! measures are those of DevBench, see THIRD_PARTY_NOTICES.md.

mod places;

use crucible_kit::{Button, Kind, Look, Size, ground};
use crucible_theme::{font, icons, size};
use rune::{
    Color, Cursor, Drag, El, Key, KeyEvent, LineCap, Path, Phase, Shadow, Shape, TextStyle, Tx, canvas_with,
    col, el, icon, row, spacer, text,
};
use rune_kit::{Placement, Popover, TextInput};

use super::{reached, row as line};
use crate::app::App;
use crate::handing::Home;
use crate::machine;
use crate::others::Reach;
use crate::settings::panel;
use places::{Places, Rect};

const HELP: &str = "map-help";
/// How far the dots of the ground stand apart.
const DOTS: f32 = 24.0;

/// What on the map is chosen.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Window,
    Computer(Home),
}

/// What part of the map is seen. As long as nobody moves it, all of it.
#[derive(Clone, Copy, Debug, Default)]
pub struct View {
    held: Option<Held>,
    /// Where the map was when a drag began.
    from: [f32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Held {
    pub at: [f32; 2],
    pub scale: f32,
}

impl Held {
    /// Closer or further away, around the middle of what is seen.
    fn zoomed(self, factor: f32, room: [f32; 2], fit: Held) -> Self {
        let scale = (self.scale * factor).clamp(fit.scale.min(0.3), 2.0);
        let ratio = scale / self.scale;
        let at = [0, 1].map(|it| room[it] / 2.0 - (room[it] / 2.0 - self.at[it]) * ratio);
        Self { at, scale }
    }

    fn rect(self, it: Rect) -> Rect {
        Rect {
            x: self.at[0] + it.x * self.scale,
            y: self.at[1] + it.y * self.scale,
            w: it.w * self.scale,
            h: it.h * self.scale,
        }
    }
}

/// How a line to a computer is drawn: its colour, how wide it is, and its dashes.
struct Wire {
    ink: Color,
    wide: f32,
    dash: Option<[f32; 2]>,
}

fn wire(reach: &Reach, look: &Look) -> Wire {
    let t = &look.theme.t;
    let quiet = |share: f32| t.muted_foreground.alpha(t.muted_foreground.a * share);
    match reach {
        Reach::Connected => Wire { ink: t.success, wide: 1.75, dash: None },
        Reach::Connecting => Wire { ink: t.warning, wide: 1.0, dash: Some([1.0, 4.0]) },
        Reach::Lost(_) => Wire { ink: quiet(0.6), wide: 1.0, dash: Some([4.0, 4.0]) },
        Reach::Off => Wire { ink: quiet(0.4), wide: 1.0, dash: Some([4.0, 4.0]) },
    }
}

/// A line along `path`, in pieces where it is dashed.
fn stroke(mut shape: Shape, path: &Path, wire: &Wire, scale: f32) -> Shape {
    let wide = wire.wide * scale;
    let Some([dash, gap]) = wire.dash.map(|it| it.map(|it| it * scale)) else {
        return shape.stroke_path(path, wide, LineCap::Round, wire.ink);
    };
    let (mut from, whole) = (0.0, path.length());
    while from < whole {
        let ends = [from, (from + dash).min(whole)].map(|it| path.sample_at(it));
        if let [Some(from), Some(to)] = ends {
            let piece = Path::new().move_to(from.point).line_to(to.point);
            shape = shape.stroke_path(&piece, wide, LineCap::Round, wire.ink);
        }
        from += dash + gap;
    }
    shape
}

/// Those whose names fit what is looked for, or `None` while nothing is.
fn found(app: &App, homes: &[Home]) -> Option<Vec<Home>> {
    let sought = app.environments.sought.text.trim().to_lowercase();
    (!sought.is_empty()).then(|| {
        homes.iter().filter(|it| app.name_of(it).to_lowercase().contains(&sought)).cloned().collect()
    })
}

pub fn card(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> El {
    let t = &look.theme.t;
    let homes = app.homes();
    let names: Vec<_> = homes.iter().map(|it| app.name_of(it)).collect();
    let wide = room - 2.0;
    let places = Places::new(&names, wide);
    let (fit, high) = places.fit(wide);
    let view = app.environments.view.held.unwrap_or(fit);
    let found = found(app, &homes);
    let line = t.border.alpha(t.border.a * 0.5);
    let ground = t.background.alpha(t.background.a * 0.5);
    let bar = row().w_full().fill(ground).center_y().px(12.0);
    let top = bar
        .clone()
        .key("bar")
        .h(41.0)
        .gap(12.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border.alpha(t.border.a * 0.6))
        .child(search(app, &homes, look))
        .children(found.as_ref().map(|it| {
            let said = if it.is_empty() {
                look.texts.map_no_match.to_owned()
            } else {
                (look.texts.matches)(it.len())
            };
            text(said).key("found").font(font::TINY).color(t.muted_foreground)
        }))
        .child(spacer())
        .child(help(app, look, layer));
    let foot = bar
        .key("foot")
        .h(39.0)
        .gap(12.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], line)
        .child(legend(look))
        .child(spacer())
        .child(zooms(look, [wide, high], fit, app.environments.view.held.is_some()));
    let details = details(app, look, &homes, layer);
    let map = scene(app, look, &homes, &places, view, found.as_deref())
        .key("map")
        .w_full()
        .h(high)
        .clip_rounded(0.0)
        .fill(ground)
        .on_key(move |app: &mut App, key: &KeyEvent, _: &mut Tx| {
            let factor = match &key.key {
                Key::Text(it) if it == "+" || it == "=" => 1.25,
                Key::Text(it) if it == "-" => 0.8,
                Key::Text(it) if it == "0" => {
                    app.environments.view.held = None;
                    return true;
                }
                Key::Escape => return app.environments.picked.take().is_some(),
                _ => return false,
            };
            app.environments.view.held = Some(view.zoomed(factor, [wide, high], fit));
            true
        });
    panel(look).child(top).child(map).child(foot).child(details)
}

fn search(app: &App, homes: &[Home], look: &Look) -> El {
    let texts = look.texts;
    let homes = homes.to_vec();
    TextInput::new(&app.environments.sought)
        .label(texts.find_machine)
        .placeholder(texts.find_machine)
        .leading_icon(&icons::SEARCH)
        .width(Some(192.0))
        .on_edit(|app: &mut App| &mut app.environments.sought)
        .on_submit(move |app: &mut App, _| {
            if let Some(first) = found(app, &homes).and_then(|it| it.into_iter().next()) {
                app.environments.picked = Some(Node::Computer(first));
            }
        })
        .build(&look.theme.kit)
        .key("find")
        .h(28.0)
        .fill(ground(look))
        .border(1.0, look.theme.t.input)
}

fn help(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let open = app.popped == Some(HELP);
    let face = Button::sign(&icons::CIRCLE_QUESTION_MARK, texts.map_help)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .on(open)
        .build(look, |app: &mut App, tx: &mut Tx| app.pop(HELP, "map-help-said".into(), tx));
    let said = |it: &str| {
        row()
            .w_full()
            .gap(8.0)
            .items_start()
            .child(text("•").font(font::SMALL).color(t.muted_foreground).a11y_hidden())
            .child(text(it.to_owned()).font(font::SMALL).color(t.muted_foreground).wrap().w(0.0).grow(1.0))
    };
    let mut popover = Popover::new("map-help-card")
        .trigger(face)
        .label(texts.map_help)
        .open(open)
        .placement(Placement::BottomEnd)
        .padding(12.0)
        .width(288.0)
        .on_close(|app: &mut App| app.popped = None);
    if open {
        let all = [texts.map_help_select, texts.map_help_move].into_iter().map(said);
        popover = popover.child(col().key("map-help-said").w_full().gap(4.0).children(all));
    }
    popover.build(&look.theme.kit, layer)
}

/// What the lines mean.
fn legend(look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let sample = |reach: Reach, said: &str| {
        let wire = wire(&reach, look);
        let line = canvas_with(move |_, _| {
            let path = Path::new().move_to([0.0, 2.0]).line_to([18.0, 2.0]);
            stroke(Shape::new(), &path, &wire, 1.0)
        });
        row()
            .gap(6.0)
            .center_y()
            .child(line.size(18.0, 4.0).a11y_hidden())
            .child(text(said.to_owned()).font(font::TINY).color(t.muted_foreground))
    };
    row()
        .key("legend")
        .gap(12.0)
        .center_y()
        .role("list")
        .label(texts.map_legend)
        .child(sample(Reach::Connected, texts.in_use))
        .child(sample(Reach::Connecting, texts.machine_connecting))
        .child(sample(Reach::Lost(String::new()), texts.machine_lost))
}

fn zooms(look: &Look, room: [f32; 2], fit: Held, held: bool) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let zoom = |key: &str, glyph, said, factor: f32| {
        Button::sign(glyph, said)
            .kind(Kind::Ghost)
            .size(Size::Xs)
            .build(look, move |app: &mut App| {
                let now = app.environments.view.held.unwrap_or(fit);
                app.environments.view.held = Some(now.zoomed(factor, room, fit));
            })
            .key(key.to_owned())
    };
    let all = Button::sign(&icons::MAXIMIZE, texts.map_fit)
        .kind(Kind::Ghost)
        .size(Size::Xs)
        .enabled(held)
        .build(look, |app: &mut App| app.environments.view.held = None)
        .key("fit");
    row()
        .key("zoom")
        .padding(3.0)
        .gap(4.0)
        .radius(size::CONTROL_RADIUS)
        .fill(t.popover.alpha(t.popover.a * 0.9))
        .border(1.0, t.border.alpha(t.border.a * 0.6))
        .child(zoom("out", &icons::MINUS, texts.zoom_out, 0.8))
        .child(zoom("in", &icons::PLUS, texts.zoom_in, 1.25))
        .child(all)
}

/// `style` as it is seen on the map.
fn scaled(style: TextStyle, scale: f32) -> TextStyle {
    TextStyle { size: style.size * scale, line_height: style.line_height * scale, ..style }
}

fn placed(it: El, at: Rect) -> El {
    it.absolute(at.x, at.y).w(at.w).h(at.h)
}

fn scene(app: &App, look: &Look, homes: &[Home], places: &Places, view: Held, found: Option<&[Home]>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let scale = view.scale;
    let picked = app.environments.picked.as_ref();
    // With one chosen, the others step back.
    let lit = |home: &Home| match picked {
        Some(Node::Computer(it)) => it == home,
        _ => true,
    };
    let faint = |home: &Home| !lit(home) || found.is_some_and(|it| !it.contains(home));
    let heading = |key: &str, x: f32, said: &str| {
        let at = view.rect(Rect { x, y: 0.0, w: 0.0, h: 0.0 });
        text(said.to_owned())
            .key(key.to_owned())
            .font(scaled(font::TINY_MEDIUM, scale))
            .color(t.muted_foreground)
            .absolute(at.x, at.y)
            .a11y_hidden()
    };
    let mut wires: Vec<_> = homes
        .iter()
        .zip(&places.routes)
        .map(|(home, route)| {
            let mut wire = wire(&app.reach_of(home), look);
            if !lit(home) {
                wire.ink = wire.ink.alpha(wire.ink.a * 0.25);
            }
            (route.path(view.at, scale), wire)
        })
        .collect();
    // They leave the window at one point, where those in use lie above the others.
    wires.sort_by(|a, b| a.1.wide.total_cmp(&b.1.wide));
    let dot = t.border;
    let [dx, dy] = view.at;
    let ground = canvas_with(move |[wide, high], _| {
        let step = DOTS * scale;
        let first = |at: f32| (at + step / 2.0).rem_euclid(step);
        let mut shape = Shape::new();
        let mut y = first(dy);
        while y < high {
            let mut x = first(dx);
            while x < wide {
                shape = shape.rounded_rect([x - 1.0, y - 1.0, 2.0, 2.0], 1.0, dot);
                x += step;
            }
            y += step;
        }
        wires.iter().fold(shape, |shape, (path, wire)| stroke(shape, path, wire, scale))
    });
    let ground =
        ground.key("ground").absolute(0.0, 0.0).w_full().h_full().cursor(Cursor::Grab).a11y_hidden().on_drag(
            move |app: &mut App, drag: &mut Drag, _: &mut Tx| {
                let state = &mut app.environments.view;
                if drag.phase == Phase::Down {
                    state.from = view.at;
                } else if drag.dx.hypot(drag.dy) > 3.0 {
                    let at = [state.from[0] + drag.dx, state.from[1] + drag.dy];
                    state.held = Some(Held { at, scale });
                }
            },
        );
    let pills = homes.iter().zip(&places.routes).map(|(home, route)| {
        let reach = app.reach_of(home);
        let said = if home.is_none() { texts.this_device } else { "SSH" };
        let (edge, ink, style) = match reach {
            Reach::Connected => (t.success.alpha(t.success.a * 0.7), t.foreground, font::TINY_MEDIUM),
            Reach::Connecting => (t.warning.alpha(t.warning.a * 0.6), t.muted_foreground, font::TINY),
            _ => (t.border, t.muted_foreground, font::TINY),
        };
        let quiet = if lit(home) { 1.0 } else { 0.45 };
        let it = row()
            .key(format!("way-{}", home.as_deref().unwrap_or_default()))
            .px(6.0 * scale)
            .center()
            .radius(route.pill.h * scale)
            .fill(t.background)
            .border(1.0, edge.alpha(edge.a * quiet))
            .child(text(said).font(scaled(style, scale)).color(ink.alpha(ink.a * quiet)).truncate().shrink())
            .a11y_hidden();
        let it = if matches!(reach, Reach::Lost(_) | Reach::Off) { it.border_dash(3.0, 3.0) } else { it };
        placed(it, view.rect(route.pill))
    });
    let window = node(look, Node::Window, picked, texts.this_device, 0.25)
        .px(15.0 * scale)
        .gap(8.0 * scale)
        .radius(places.window.h * scale)
        .child(icon(&icons::APP_WINDOW, 16.0 * scale).color(t.muted_foreground).a11y_hidden())
        .child(
            text(texts.this_device)
                .font(scaled(font::SMALL_SEMIBOLD, scale))
                .color(t.foreground)
                .truncate()
                .shrink(),
        );
    let computers = homes.iter().zip(&places.computers).map(|(home, at)| {
        let card = computer(app, home, look, picked, scale);
        placed(if faint(home) { card.opacity(0.4) } else { card }, view.rect(*at))
    });
    el().role("group")
        .label(texts.map_name)
        .focus_group()
        .child(ground)
        .child(heading("window-title", places.window.x, texts.this_app))
        .child(heading(
            "computers-title",
            places.computers.first().map_or(0.0, |it| it.x),
            texts.environments,
        ))
        .children(pills)
        .child(placed(window, view.rect(places.window)))
        .children(computers)
}

/// What a press chooses, or no longer when it is chosen.
fn node(look: &Look, node: Node, picked: Option<&Node>, said: &str, edge: f32) -> El {
    let t = &look.theme.t;
    let on = picked == Some(&node);
    let key = match &node {
        Node::Window => "node-window".to_owned(),
        Node::Computer(home) => format!("node-{}", home.as_deref().unwrap_or("this").replace('/', "-")),
    };
    let it = row()
        .key(key)
        .center_y()
        .fill(t.card)
        .border(1.0, if on { t.primary } else { t.foreground.alpha(edge) })
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said.to_owned())
        .a11y_selected(on)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .on_press(move |app: &mut App| {
            let picked = &mut app.environments.picked;
            *picked = (picked.as_ref() != Some(&node)).then(|| node.clone());
        });
    if on { it } else { it.hover_border(t.foreground.alpha(0.45)) }
}

fn computer(app: &App, home: &Home, look: &Look, picked: Option<&Node>, scale: f32) -> El {
    const SIGN: f32 = 24.0;
    let (t, texts) = (&look.theme.t, look.texts);
    let reach = app.reach_of(home);
    let off = reach == Reach::Off;
    let color = match reach {
        Reach::Connected => t.success,
        Reach::Connecting => t.warning,
        Reach::Lost(_) => t.destructive,
        Reach::Off => t.muted_foreground.alpha(t.muted_foreground.a * 0.4),
    };
    let card = t.card;
    let dot = el()
        .key("dot")
        .absolute(18.0 * scale, 18.0 * scale)
        .size(10.0 * scale, 10.0 * scale)
        .radius(5.0 * scale)
        .fill(color)
        .border(2.0 * scale, card);
    let picture = icon(app.picture_of(home), 14.0 * scale).color(t.foreground.alpha(0.8));
    let sign = row()
        .key("sign")
        .size(SIGN * scale, SIGN * scale)
        .center()
        .radius(6.0 * scale)
        .fill(t.muted)
        .child(picture)
        .child(dot)
        .a11y_hidden();
    let name = app.name_of(home);
    // Why it does not answer stands below the map.
    let status = match &reach {
        Reach::Lost(_) => texts.machine_lost.to_owned(),
        it => reached(it, texts),
    };
    let said = format!("{name}, {status}");
    let words = col()
        .key("words")
        .w(0.0)
        .grow(1.0)
        .pr(6.0 * scale)
        .child(
            text(name)
                .key("name")
                .font(scaled(font::SMALL_SEMIBOLD, scale))
                .color(t.foreground)
                .wrap()
                .wrap_anywhere()
                .max_lines(2),
        )
        .child(
            text(status).key("status").font(scaled(font::TINY, scale)).color(t.muted_foreground).truncate(),
        );
    let shadow = Shadow { y: 1.0, blur: 3.0, color: Color::BLACK.alpha(0.05), ..Shadow::default() };
    let it = node(look, Node::Computer(home.clone()), picked, &said, if off { 0.25 } else { 0.2 })
        .px(11.0 * scale)
        .gap(8.0 * scale)
        .radius(size::CONTROL_RADIUS)
        .box_shadow(shadow)
        .child(if off { sign.opacity(0.6) } else { sign })
        .child(if off { words.opacity(0.7) } else { words });
    if off { it.border_dash(3.0, 3.0) } else { it }
}

/// What is chosen, with what the list has for it, or how many there are.
fn details(app: &App, look: &Look, homes: &[Home], layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let title = |it: String| text(it).key("title").font(font::UI_MEDIUM).color(t.foreground);
    let quiet = |key: &str, it: String| {
        text(it).key(key.to_owned()).font(font::SMALL).color(t.muted_foreground).wrap()
    };
    let part = || col().key("part").w_full().px(16.0).py(12.0).gap(8.0);
    let body = match &app.environments.picked {
        Some(Node::Window) => {
            let connected = homes.iter().filter(|it| app.reach_of(it) == Reach::Connected).count();
            let of = texts.connected_of.replacen("{}", &connected.to_string(), 1);
            let of = of.replacen("{}", &homes.len().to_string(), 1);
            let head =
                row().gap(8.0).center_y().child(title(texts.this_device.into())).child(quiet("of", of));
            part().child(head).child(quiet("what", texts.map_window_detail.into()))
        }
        Some(Node::Computer(home)) if homes.contains(home) => {
            let load = match home {
                None => app.machine.load.as_ref(),
                Some(address) => app.others.get(address).and_then(|it| it.load.as_ref()),
            };
            // Away, it still says what it is.
            let connected = app.reach_of(home) == Reach::Connected;
            let load = load.map(|it| if connected { machine::busy(it, texts) } else { it.system.clone() });
            let load = load.filter(|it| !it.is_empty()).map(|it| quiet("load", it));
            let cards = home.as_ref().and_then(|it| app.others.get(it)).and_then(App::wakeable);
            let cards = cards.map(|it| quiet("wakes", texts.woken_by.replacen("{}", &it.join(", "), 1)));
            let work = home.is_none().then(|| machine::doing(app, texts)).flatten();
            let more: Vec<_> =
                load.into_iter().chain(work.map(|it| quiet("work", it))).chain(cards).collect();
            let more = (!more.is_empty()).then(|| {
                let line = t.border.alpha(t.border.a * 0.6);
                part().gap(4.0).border_sides([1.0, 0.0, 0.0, 0.0], line).children(more)
            });
            col().w_full().child(line::line(app, home, look, layer)).children(more)
        }
        _ => part().child(title((texts.machines_many)(homes.len()))),
    };
    col()
        .key("details")
        .w_full()
        .min_h(81.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border.alpha(t.border.a * 0.6))
        .role("group")
        .label(texts.details)
        .child(body.key("body"))
}
