//! Where a new thread starts: what to build and in which project, right above the field for the first message.

use crucible_kit::Look;
use crucible_theme::{font, size};
use rune::{Cursor, El, ScrollSpec, TextStyle, Tx, col, el, row, text};

use crate::app::{App, Connection};
use crate::banner::{Note, Rank, warning};
use crate::choice::{Of, choice};
use crate::{environments, info, sidebar};

/// From the middle of the page up to the top of the field.
const RAISED: f32 = 80.0;
/// So much higher it is with something below it.
const GLANCE: f32 = 120.0;
/// A window this low has the field near its bottom instead.
const LOW: f32 = 544.0;
const LOW_FIELD: f32 = 192.0;
/// A window narrower than this has the project's name below the question.
const INLINE: f32 = 1024.0;
const GAP: f32 = 8.0;

pub const QUESTION: TextStyle = TextStyle::new(30.0, 400.0).lh(36.0).tracking(-0.75);
const PROJECT: TextStyle = TextStyle::new(30.0, 500.0).lh(36.0).tracking(-0.75);
const PROJECT_BELOW: TextStyle = TextStyle::new(16.0, 500.0).lh(24.0);

/// `dock` is where the first message is written, `width` is how wide the page is and `high` the window.
pub fn page(app: &App, look: &Look, dock: El, width: f32, high: f32, layer: &mut Vec<El>) -> El {
    let room = (high - look.bar).max(0.0);
    let head = col()
        .key("head")
        .w_full()
        .items_center()
        .pb(16.0)
        .child(question(app, look, width, layer))
        .children(aside(app, look, layer));
    let above = col().key("above").w_full().items_center().justify_end().child(head);
    let field = row().key("field").w_full().justify_center().child(dock.shrink());
    let place = col().key("hero").w_full().px(info::side(app));
    let room_beside = (width - 2.0 * info::side(app)).min(look.chat);
    let glance = (high > LOW).then(|| crate::usage::glance::cards(app, look, room_beside)).flatten();
    // With the use of the agents below it the field stands higher.
    let raised = if glance.is_some() { RAISED + GLANCE } else { RAISED };
    let glance = glance.map(|it| {
        let it = it.max_w(look.chat).shrink();
        row().key("below").w_full().pt(20.0).justify_center().child(it)
    });
    let place = if high <= LOW {
        // More in the field pushes it up, as there is no room below it.
        place.min_h(room).child(above.grow(1.0)).child(field.min_h(LOW_FIELD).items_start())
    } else {
        place
            .child(above.min_h((room / 2.0 - raised).max(0.0)))
            .child(field)
            .children(glance)
            .pb(size::PAGE_SIDE)
    };
    col().key("main").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(place)
}

fn question(app: &App, look: &Look, width: f32, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let words =
        |key: &str, said: &str| text(said.to_owned()).key(key.to_owned()).font(QUESTION).color(t.foreground);
    let line = row().key("question").max_w_full().gap(GAP).justify_center();
    let Some(project) = app.project().and_then(|it| app.state.projects.get(&it)) else {
        if app.free {
            return line.child(words("said", texts.question_free));
        }
        if app.state.projects.is_empty() {
            return line.child(words("said", texts.question_first).wrap());
        }
        let choose = project_name(texts.choose_project, PROJECT, look);
        return line
            .child(choice(app, Of::Projects, choose, look, layer))
            .child(words("said", texts.question_none));
    };
    let title = app.title_of(project);
    let (before, after) = texts.question_in.split_once("{}").unwrap_or((texts.question_in, ""));
    let long = |said: &str, font| rune::text::measure(said, &[], font, None).0.ceil();
    let needs = long(before.trim_end(), QUESTION) + GAP + long(&title, PROJECT) + long(after, QUESTION);
    // Beside the card the page is only a part of the window.
    let wide = app.roomy.get() || width + sidebar::taken(app) >= INLINE;
    let beside = wide && needs <= (width - 2.0 * info::side(app)).min(look.chat);
    let name = project_name(&title, if beside { PROJECT } else { PROJECT_BELOW }, look);
    let name = choice(app, Of::Projects, name, look, layer);
    if beside {
        let name = row().key("name").child(name).child(words("after", after));
        line.child(words("before", before.trim_end())).child(name)
    } else {
        let line = col().key("question").w_full().gap(GAP).items_center();
        line.child(words("said", texts.question).wrap()).child(row().key("name").max_w_full().child(name))
    }
}

/// Opens the list of projects. The line below it shows that while it is pointed at.
fn project_name(name: &str, font: TextStyle, look: &Look) -> El {
    let t = &look.theme.t;
    let line = el()
        .key("line")
        .absolute(0.0, font.line_height - 5.0)
        .w_full()
        .h(font.size / 20.0)
        .fill(t.foreground)
        .opacity(0.0)
        .group_opacity(0.0, 1.0);
    row()
        .min_w(0.0)
        .shrink()
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("combobox")
        .label(name.to_owned())
        .focusable(true)
        .focus_ring(2.0, 2.0, look.focus)
        .child(text(name.to_owned()).key("said").font(font).color(t.foreground).truncate().shrink())
        .child(line)
}

/// The way to a thread without a project, and back from it.
fn aside(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let texts = look.texts;
    let line = row().key("aside").max_w_full().mt(8.0).h(24.0).center_y().justify_center();
    if app.free {
        let name = project_name(texts.without_project, font::UI_MEDIUM, look);
        let any = !app.state.projects.is_empty();
        return any.then(|| line.child(choice(app, Of::Projects, name, look, layer)));
    }
    let t = &look.theme.t;
    let free = row()
        .key("without")
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(texts.start_free)
        .h_full()
        .center_y()
        .focusable(true)
        .focus_ring(2.0, 2.0, look.focus)
        .child(
            text(texts.start_free).font(font::UI_MEDIUM).color(t.muted_foreground).group_color(t.foreground),
        )
        .on_press(|app: &mut App, tx: &mut Tx| {
            app.choose_project(None);
            app.write(tx);
        });
    Some(line.child(free))
}

/// Above the field, while the first message cannot go anywhere.
pub fn missing(app: &App, look: &Look) -> Option<Note> {
    if app.open.is_some() || app.connection != Connection::Connected {
        return None;
    }
    let said = environments::missing(app, look.texts).or_else(|| {
        let problem = || app.accounts_here().iter().find_map(|it| it.problem.clone());
        app.account().is_none().then(|| problem().unwrap_or_else(|| look.texts.no_agent.to_owned()))
    })?;
    Some(Note::new("missing", warning(look), said).rank(Rank::Warns))
}
