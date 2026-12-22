//! Services that only write short texts: which there are, the dialog that sets one up, and the models of one.

use crucible_kit::{Button, Kind, Look, Size, working};
use crucible_proto::{Generator, KNOWN_GENERATORS};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, LiveRegion, ScrollSpec, TextEdit, TextStyle, Tx, col, el, icon, row, spacer, text};
use rune_kit::{ControlSize, Menu, MenuItem, MenuState, Placement, Switch, TextInput};

use super::lines::{card, headed, held};
use super::secrets::source;
use super::starts;
use crate::app::App;
use crate::confirm::Confirm;
use crate::emblem;
use crate::generators::{Form, KEY, Listed, PLACE, URL};
use crate::picker::Wish;
use crate::reason;
use crate::sheet::Sheet;
use crate::steps::steps;

const WIDTH: f32 = 576.0;
const LIST_WIDTH: f32 = 448.0;
/// With more models than this, one can search them.
const MANY: usize = 8;
const SIGN: f32 = 20.0;
const MONO: TextStyle = TextStyle::new(12.0, 400.0).mono().lh(16.0);

pub fn group(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let all = &app.writing.as_ref()?.generators;
    let title = text(texts.generators).key("title").font(font::SECTION).color(t.foreground);
    let add = Button::new(texts.generator_add)
        .kind(Kind::Outline)
        .size(Size::Xs)
        .glyph(&icons::PLUS)
        .sign_size(12.0)
        .build(look, |app: &mut App, tx: &mut Tx| app.add_generator(tx))
        .key("add");
    let head = row().key("head").w_full().min_h(28.0).px(16.0).center_y().justify_between();
    let head = head.child(title).child(held(look, add));
    let rows = if all.is_empty() {
        let line =
            super::lines::line_with(look, texts.generators_none, Some(texts.generators_none_detail), None);
        vec![line.key("none")]
    } else {
        all.iter().map(|it| one(app, it, look, layer)).collect()
    };
    dialogs(app, look, layer);
    Some(headed("generators", head, card(look, rows)))
}

fn sign(it: &Generator, look: &Look) -> El {
    emblem::agent(it.brand(), look, SIGN)
}

fn one(app: &App, it: &Generator, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (name, id) = (it.called(), it.id.clone());
    let named = row()
        .key("named")
        .gap(10.0)
        .center_y()
        .child(sign(it, look))
        .child(text(name.to_owned()).font(font::UI_MEDIUM).color(t.foreground).truncate().shrink());
    let place = it.url.split_once("://").map_or(it.url.as_str(), |it| it.1);
    let place = if it.off { texts.generator_off.replace("{}", place) } else { place.to_owned() };
    let place = text(place).key("place").font(font::SMALL).color(t.muted_foreground).truncate();
    // Below the name, not below the sign.
    let place = row().w_full().min_w(0.0).pl(SIGN + 10.0).child(place.shrink());
    let options = texts.generator_more.replace("{}", name);
    let trigger = Button::sign(&icons::ELLIPSIS_VERTICAL, &options)
        .kind(Kind::GhostMuted)
        .size(Size::Sm)
        .build(look, |_: &mut App| {});
    let state = app.generators.menu.as_ref().filter(|it| it.0 == id);
    let state = state.map(|it| it.1.clone()).unwrap_or_default();
    let of = id.clone();
    let act = |act: fn(&mut App, &str)| {
        let id = id.clone();
        move |app: &mut App| act(app, &id)
    };
    let menu = Menu::new(format!("generator-{id}-menu"))
        .label(options)
        .trigger(trigger)
        .placement(Placement::BottomEnd)
        .open_state(&state, move |app: &mut App| {
            let menu = &mut app.generators.menu;
            if menu.as_ref().is_none_or(|it| it.0 != of) {
                *menu = Some((of.clone(), MenuState::default()));
            }
            &mut menu.as_mut().expect("it was just put there").1
        })
        .item(MenuItem::new(texts.generator_edit).key("edit").on_select(act(App::edit_generator)))
        .item(
            MenuItem::new(texts.generator_models)
                .key("models")
                .aria_disabled(it.off)
                .on_select(act(App::list_generator)),
        )
        .item(
            MenuItem::new(texts.remove)
                .key("remove")
                .danger(true)
                .on_select(act(|app, id| app.generators.removing = Some(id.to_owned()))),
        );
    let (off, of) = (it.off, id.clone());
    let switch = Switch::new(!off)
        .key("choice")
        .label(texts.generator_enable.replace("{}", name))
        .hide_label()
        .control_size(ControlSize::Regular)
        .on_toggle_tx(move |app: &mut App, _: &mut Tx| app.switch_generator(&of, off))
        .build(&look.theme.kit)
        .min_h(size::TARGET)
        .center_y();
    let end = row().key("end").gap(8.0).center_y();
    let end = end.child(menu.build(&look.theme.kit, layer)).child(switch);
    row()
        .key(format!("generator-{id}"))
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(12.0)
        .center_y()
        .child(col().key("about").grow(1.0).min_w(0.0).gap(4.0).child(named).child(place))
        .child(held(look, end))
}

fn dialogs(app: &App, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    if let Some(form) = &app.generators.form {
        form_dialog(app, form, look, layer);
    } else if let Some(listed) = &app.generators.listed
        && let Some(of) = app.generator(&listed.id)
    {
        models_dialog(listed, of, look, layer);
    } else if let Some(of) = app.generators.removing.as_ref().and_then(|it| app.generator(it)) {
        Confirm {
            key: "remove-generator",
            title: &texts.mcp_remove.replace("{}", of.called()),
            why: texts.generator_remove_why,
            lines: Vec::new(),
            cancel: (texts.cancel, |app: &mut App| app.generators.removing = None),
            act: Some((texts.remove, App::remove_generator)),
            harmless: false,
        }
        .show(look, layer);
    }
}

fn form_dialog(app: &App, form: &Form, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    let title = match &form.before {
        Some(before) => texts.generator_change.replace("{}", before.called()),
        None => texts.generator_new.to_owned(),
    };
    let button = |words, kind| Button::new(words).kind(kind);
    // The lists of the models open over the dialog.
    let mut lists = Vec::new();
    let (body, buttons) = if form.kept {
        let back = button(texts.back, Kind::Ghost).build(look, |app: &mut App| back(app, 0)).key("back");
        let done = button(texts.done_publishing, Kind::Main).build(look, App::close_generator).key("act");
        (uses(app, form, look, &mut lists), vec![back, spacer(), done])
    } else {
        let cancel = button(texts.cancel, Kind::Outline).build(look, App::close_generator).key("back");
        let act = match (&form.before, form.is_busy()) {
            (_, true) => button(texts.generator_connecting, Kind::Main)
                .before(working(look, look.theme.t.primary_foreground)),
            (Some(_), _) => button(texts.generator_save, Kind::Main),
            (None, _) => button(texts.generator_connect, Kind::Main),
        };
        let act = act.enabled(form.can_connect()).build(look, App::connect_generator).key("act");
        (connect(app, form, look, &mut lists), vec![cancel, act])
    };
    let names = [(texts.generator_connect, None), (texts.generator_use, None)];
    let steps = steps(&names, usize::from(form.kept), false, Some(back), look);
    Sheet {
        key: "generator",
        title: &title,
        why: texts.generator_why,
        width: WIDTH,
        body: Some(body),
        buttons,
        back: App::close_generator,
    }
    .guided(steps, look, layer);
    layer.extend(lists);
}

/// To the first step.
fn back(app: &mut App, _: usize) {
    if let Some(form) = &mut app.generators.form {
        form.kept = false;
    }
}

fn titled(key: &str, said: &str, field: El, look: &Look) -> El {
    let said = text(said.to_owned()).font(font::UI_MEDIUM).color(look.theme.t.foreground);
    col().key(key.to_owned()).w_full().gap(6.0).child(said).child(field)
}

/// What went wrong, below what it is about.
fn wrong(said: String, style: TextStyle, look: &Look) -> El {
    let said = text(said).font(style).color(look.theme.error).wrap().wrap_anywhere().selectable(true);
    col().key("problem").w_full().role("alert").live_region(LiveRegion::Assertive).child(said)
}

fn connect(app: &App, form: &Form, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let field = |edit: &TextEdit, label: &str, hint: &str, of: fn(&mut Form) -> &mut TextEdit| {
        TextInput::new(edit)
            .label(label)
            .placeholder(hint)
            .width(None)
            .on_edit(move |app: &mut App| app.generator_field(of))
            .on_submit(|app: &mut App, _| app.connect_generator())
    };
    let services = form.before.is_none().then(|| {
        let known = KNOWN_GENERATORS.iter().map(|it| (it.1, Some(it.0)));
        let all = known.chain([(texts.generator_custom, None)]).enumerate();
        let all = all.map(|(at, (name, brand))| service(at, name, brand, at == form.known, look));
        let all = row().w_full().gap(8.0).role("radiogroup").label(texts.generator_service).children(all);
        titled("service", texts.generator_service, all, look)
    });
    let url = form.wants_url().then(|| {
        let field = field(&form.url, texts.generator_url, "http://localhost:11434/v1", |it| &mut it.url);
        titled("url", texts.generator_url, field.build(&theme.kit).key(URL), look)
    });
    let kept = form.before.as_ref().is_some_and(|it| it.has_key && it.key_from.is_none());
    let hint = if kept { "••••••••" } else { "" };
    let typed = form.store.is_none();
    let key = if typed {
        field(&form.key, texts.generator_key, hint, |it| &mut it.key).secure().build(&theme.kit).key(KEY)
    } else {
        let label = texts.secret_reference_of.replacen("{}", texts.generator_key, 1);
        let place = field(&form.place, &label, "op://vault/item/field", |it| &mut it.place);
        place.build(&theme.kit).key(PLACE)
    };
    let source = source::offered(app, form.store.as_deref()).then(|| {
        let (chosen, choose) = (form.store.as_deref(), App::choose_key_source);
        source::pick(app, look, "generator-key-source".into(), texts.generator_key, chosen, choose, layer)
    });
    let key = row().key("key-from").w_full().gap(6.0).children(source).child(key.w(0.0).grow(1.0));
    let misplaced =
        form.misplaced().then(|| self::wrong(texts.bad_secret_reference.to_owned(), font::SMALL, look));
    let key = col().w_full().gap(4.0).child(key).children(misplaced);
    let label = if form.wants_key() { texts.generator_key } else { texts.generator_key_optional };
    let key = titled("key", label, key, look);
    let known = KNOWN_GENERATORS.get(form.known).map(|it| it.1);
    let hint = form.before.as_ref().map(Generator::called).or(known).unwrap_or(texts.generator_name_hint);
    let name = field(&form.name, texts.generator_name, hint, |it| &mut it.name);
    let name = titled("name", texts.generator_name, name.build(&theme.kit).key("generator-name"), look);
    let problem = form.problem().map(|it| wrong(reason::said(it, texts), font::UI, look));
    let all = col().w_full().gap(16.0).children(services).children(url).child(key).child(name);
    all.children(problem)
}

/// One of the services to choose from.
fn service(at: usize, name: &str, brand: Option<&str>, chosen: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let sign = match brand {
        Some(brand) => emblem::agent(brand, look, SIGN),
        None => icon(&icons::SERVER, SIGN).color(if chosen { t.foreground } else { t.muted_foreground }),
    };
    let ink = if chosen { t.foreground } else { t.muted_foreground };
    let style = if chosen { font::UI_MEDIUM } else { font::UI };
    let face = col()
        .key(format!("service-{at}"))
        .w(0.0)
        .grow(1.0)
        .px(8.0)
        .py(12.0)
        .gap(8.0)
        .items_center()
        .radius(size::CONTROL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("radio")
        .checked(chosen)
        .label(name.to_owned())
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .on_press(move |app: &mut App, tx: &mut Tx| app.choose_service(at, tx))
        .child(sign.a11y_hidden())
        .child(
            text(name.to_owned()).font(style).color(ink).group_color(t.foreground).truncate().a11y_hidden(),
        );
    if chosen {
        face.fill(t.primary.alpha(0.05)).border(2.0, t.primary)
    } else {
        let hover = t.accent.alpha(t.accent.a * 0.5);
        face.hover_group()
            .padding(1.0)
            .px(8.0)
            .py(12.0)
            .fill(t.background)
            .border(1.0, t.border)
            .hover_fill(hover)
    }
}

/// What short texts are written for, each with the model that does it.
fn uses(app: &App, form: &Form, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let ready = app.generator(&form.id).map(|it| {
        let ready = if it.models.len() == 1 { texts.generator_ready_one } else { texts.generator_ready };
        ready.replacen("{}", it.called(), 1).replacen("{}", &it.models.len().to_string(), 1)
    });
    let ready = ready.map(|it| text(it).key("ready").font(font::UI).color(t.muted_foreground).wrap());
    let both = [(Wish::Writer, texts.generator_writes), (Wish::ForgeWriter, texts.generator_commits)];
    let both = both.map(|(wish, name)| used_for(app, form, wish, name, look, layer));
    col().w_full().gap(16.0).children(ready).children(both)
}

fn used_for(app: &App, form: &Form, wish: Wish, name: &str, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let which = app.can_try(wish);
    // Also where there is no button, so that the lists end below each other.
    let any = [Wish::Writer, Wish::ForgeWriter].into_iter().any(|it| app.can_try(it).is_some());
    let room = rune::text::measure(texts.generator_try, &[], font::SMALL_MEDIUM, None).0.ceil() + 18.0;
    let trial = which.as_ref().and_then(|(account, model)| form.trial(account, model));
    let small = |it: String| text(it).key("said").font(font::SMALL).color(t.muted_foreground).wrap();
    let said = match trial.map(|it| (&it.model, &it.answer)) {
        Some((_, Some(Err(failure)))) => Some(wrong(reason::said(failure, texts), font::SMALL, look)),
        Some((model, Some(Ok(())))) => {
            Some(small(texts.generator_answered.replace("{}", model)).role("status"))
        }
        _ if wish == Wish::ForgeWriter && app.default_model(wish).is_none() => {
            Some(small(texts.generator_follows.to_owned()))
        }
        _ => None,
    };
    let test = which.map(|_| {
        let busy = trial.is_some_and(|it| it.answer.is_none());
        let test = Button::new(texts.generator_try).kind(Kind::Outline).size(Size::Xs).enabled(!busy);
        let test = if busy { test.before(working(look, t.muted_foreground)) } else { test };
        test.build(look, move |app: &mut App| app.try_generator(wish)).key("test")
    });
    let name_said = text(name.to_owned()).font(font::UI).color(t.foreground).wrap();
    row()
        .key(if wish == Wish::Writer { "writes" } else { "commits" })
        .w_full()
        .gap(8.0)
        .center_y()
        .child(col().key("about").w(0.0).grow(1.0).min_w(0.0).gap(2.0).child(name_said).children(said))
        .child(starts::fields(app, wish, name, look, layer).gap(6.0))
        .children(any.then(|| row().key("room").min_w(room).justify_end().children(test)))
}

fn models_dialog(listed: &Listed, of: &Generator, look: &Look, layer: &mut Vec<El>) {
    let (theme, texts) = (&look.theme, look.texts);
    let t = &theme.t;
    let count = of.models.len();
    let why = if count == 1 { texts.generator_list_one } else { texts.generator_list_why };
    let search = (count > MANY).then(|| {
        TextInput::new(&listed.search)
            .label(texts.generator_search)
            .placeholder(texts.generator_search)
            .width(None)
            .on_edit(|app: &mut App| match &mut app.generators.listed {
                Some(listed) => &mut listed.search,
                // It is gone with its dialog.
                None => &mut app.folder,
            })
            .build(&theme.kit)
            .key("search")
    });
    let words = listed.search.text.trim().to_lowercase();
    let fits = |it: &str| it.to_lowercase().contains(&words);
    let line = |parts: &mut Vec<El>, it: &crucible_proto::Model| {
        if !parts.is_empty() {
            let line = el().key(format!("line-{}", parts.len())).w_full().h(1.0);
            parts.push(line.fill(t.border.alpha(t.border.a * 0.6)).a11y_hidden());
        }
        let name = text(it.name.clone()).font(font::UI).color(t.foreground).truncate();
        let id =
            (it.name != it.id).then(|| text(it.id.clone()).font(MONO).color(t.muted_foreground).truncate());
        let words = col().key(format!("model-{}", it.id)).w_full().px(12.0).py(8.0).role("listitem");
        parts.push(words.child(name).children(id));
    };
    let mut lines = Vec::new();
    of.models.iter().filter(|it| fits(&it.id) || fits(&it.name)).for_each(|it| line(&mut lines, it));
    if lines.is_empty() {
        let none = text(texts.generator_no_match).font(font::UI).color(t.muted_foreground);
        lines.push(row().key("none").px(12.0).py(8.0).child(none));
    }
    let list = col()
        .key("list")
        .w_full()
        .max_h(320.0)
        .padding(1.0)
        .radius(size::CONTROL_RADIUS)
        .clip_rounded(size::CONTROL_RADIUS)
        .border(1.0, t.border)
        .role("list")
        .label(texts.models)
        .scroll(ScrollSpec::default())
        .children(lines);
    let problem = listed.problem.as_ref().map(|it| wrong(reason::said(it, texts), font::UI, look));
    let refresh = Button::new(texts.refresh_log).kind(Kind::Outline).enabled(!listed.is_busy());
    let refresh = if listed.is_busy() {
        refresh.before(working(look, t.muted_foreground))
    } else {
        refresh.glyph(&icons::REFRESH)
    };
    Sheet {
        key: "generator-models",
        title: &texts.generator_list.replace("{}", of.called()),
        why: &why.replace("{}", &count.to_string()),
        width: LIST_WIDTH,
        body: Some(col().w_full().gap(8.0).children(problem).children(search).child(list)),
        buttons: vec![
            refresh.build(look, App::look_at_generator).key("refresh"),
            Button::new(texts.done_publishing)
                .kind(Kind::Main)
                .build(look, |app: &mut App| app.generators.listed = None)
                .key("act"),
        ],
        back: |app| app.generators.listed = None,
    }
    .bare(look, layer);
}
