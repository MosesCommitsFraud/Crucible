//! Made-up states to look at: `crucible-desktop --snap out.png --scene conversation --theme dark`.
//!
//! `CRUCIBLE_DEMO_LANGUAGE=en` or `=de` writes a scene in that language, whatever the system speaks, and
//! `CRUCIBLE_DEMO_THEME=cloudbreaker` draws it in that theme.

use std::path::Path;
use std::sync::Arc;

use crucible_chat::Part;
use crucible_client::ssh::{Found, Keys};
use crucible_client::{Route, Update};
use crucible_diff::{Aside, Comment, Source, touched};
use crucible_files::{Edit, Habits};
use crucible_kit::Look;
use crucible_proto::message::Status;
use crucible_proto::*;
use crucible_theme::{Named, icons};
use rune::{ClipboardImage, El, PointerPress, TextEdit, Tx, el, icon, row};

use crate::agents::Signing;
use crate::app::{App, Connection, Notice, Setup};
use crate::attach::{Attached, plain};
use crate::choice::Of;
use crate::commit::{self, Act, Committing, Doing, Leaving, Onward, Writing};
use crate::enlarged::Drawing;
use crate::environments::balance::Liking;
use crate::files::{Editor, EditorKind};
use crate::link::{News, PullsFound};
use crate::notices::{Told, Why};
use crate::others::{Joining, Step};
use crate::overview::{self, Grouping, Only};
use crate::palette::View;
use crate::point::{On, Pointing};
use crate::preparing::Known;
use crate::project::Listed;
use crate::publish::{self, Publishing};
use crate::restore::GoingBack;
use crate::said::Seeker;
use crate::screen::Shown;
use crate::settings::{Language, Page};
use crate::sidebar::{Below, Layout};
use crate::sorting::Row;
use crate::tabs::Tab;
use crate::terminals::{Group, Rack};
use crate::themes;
use crate::usage::{Cause, Measure};
use crate::worktree::{Tree, Unsaved};

mod branches;
mod busy;
mod everything;
mod graph;
mod harbor;
mod hosts;
mod issues;
pub mod joined;
pub mod outputs;
pub mod pasted;
pub mod previews;
mod providers;
mod pull;
pub mod pulls;
mod tools;
mod tracked;
mod usage;
pub mod voice;

pub type Scene = (&'static str, fn(&mut App));

/// What the three buttons of a window take on Windows.
pub const BUTTONS: f32 = 3.0 * rune::Titlebar::CAPTION_BUTTON_WIDTH;

/// The file of a theme.
const THEME: &str = r##"{
  "version": 1,
  "name": "Aurora",
  "appearance": "dark",
  "managed": true,
  "canvas": "#101820",
  "accent": "#5eead4",
  "colors": {
    "canvas": "#101820",
    "accent": "#5eead4"
  }
}
"##;

/// Themes of one extension.
fn collection(app: &mut App) {
    let shades = [
        ("Quiet Day", "light", "#f7f5f0", "#b4552d"),
        ("Quiet Fog", "light", "#eef1f4", "#2f6f9f"),
        ("Quiet Night", "dark", "#14161b", "#8fb4ff"),
        ("Quiet Dusk", "dark", "#1d1622", "#e08fb0"),
        ("Quiet Wood", "dark", "#17201a", "#8fce9b"),
        ("Quiet Coal", "dark", "#101010", "#e0b56a"),
    ];
    for (name, appearance, canvas, accent) in shades {
        let theme = serde_json::json!({
            "version": 1, "name": name, "appearance": appearance, "canvas": canvas, "accent": accent,
            "colors": {"canvas": canvas, "accent": accent},
            "collection": {"id": "open-vsx:demo.quiet", "label": "Quiet"},
        });
        app.themes.adding = Some(themes::Adding::of(&theme.to_string()));
        app.take_theme(&crucible_kit::ENGLISH);
    }
    app.settings.theme = themes::both(Named::Crucible);
}

/// What a contrast theme asks for: window, text, the selection and the writing on it, and the edge of a button.
pub fn contrast(
    window: u32,
    text: u32,
    highlight: u32,
    on_highlight: u32,
    edge: u32,
) -> rune::SystemContrast {
    let color = rune::Color::srgb;
    rune::SystemContrast {
        window: color(window),
        text: color(text),
        highlight: color(highlight),
        highlight_text: color(on_highlight),
        disabled: color(text).mix(color(window), 0.4),
        button: color(window),
        button_text: color(edge),
        link: color(highlight),
    }
}

/// Stands in for the buttons that only Windows itself draws.
pub fn caption(width: f32, look: &Look) -> El {
    let line = || el().size(10.0, 1.0).fill(look.theme.text);
    let square = || el().size(10.0, 10.0).border(1.0, look.theme.text);
    let cross = || icon(&icons::X, 15.0).color(look.theme.text);
    let signs = [line(), square(), cross()];
    row()
        .key("caption")
        .absolute(0.0, 0.0)
        .w_full()
        .justify_end()
        .children(signs.map(|it| row().size(width / 3.0, look.bar).center().child(it)))
}

/// What the buttons of a window take at the left on macOS, in a title bar of this height.
pub const LIGHTS: f32 = 78.0;

/// Stands in for the buttons that only macOS itself draws.
pub fn lights(look: &Look) -> El {
    let light =
        |at: usize| el().key(at.to_string()).size(12.0, 12.0).radius(6.0).fill(look.theme.frame_muted);
    row()
        .key("lights")
        .absolute(0.0, 0.0)
        .h(look.bar)
        .pl(16.0)
        .gap(8.0)
        .center_y()
        .children((0..3).map(light))
}

/// The language asked for in the environment, for looking at a scene in one that the system does not speak.
pub fn language() -> Option<Language> {
    match std::env::var("CRUCIBLE_DEMO_LANGUAGE").ok()?.as_str() {
        "de" => Some(Language::German),
        "en" => Some(Language::English),
        _ => None,
    }
}

/// The theme asked for in the environment, for looking at any scene in it.
pub fn theme() -> Option<Named> {
    let asked = std::env::var("CRUCIBLE_DEMO_THEME").ok()?;
    Named::ALL.into_iter().find(|it| format!("{it:?}").eq_ignore_ascii_case(&asked))
}

/// Every scene there is.
pub const SCENES: &[Scene] = {
    const PARTS: [&[Scene]; 16] = [
        OWN,
        busy::SCENES,
        everything::SCENES,
        graph::SCENES,
        harbor::SCENES,
        hosts::SCENES,
        joined::SCENES,
        issues::SCENES,
        outputs::SCENES,
        pasted::SCENES,
        providers::SCENES,
        pull::SCENES,
        pulls::SCENES,
        tools::SCENES,
        usage::SCENES,
        voice::SCENES,
    ];
    const COUNT: usize = {
        let (mut count, mut at) = (0, 0);
        while at < PARTS.len() {
            count += PARTS[at].len();
            at += 1;
        }
        count
    };
    static ALL: [Scene; COUNT] = {
        let (mut all, mut at, mut part) = ([OWN[0]; COUNT], 0, 0);
        while part < PARTS.len() {
            let mut own = 0;
            while own < PARTS[part].len() {
                all[at] = PARTS[part][own];
                (at, own) = (at + 1, own + 1);
            }
            part += 1;
        }
        all
    };
    &ALL
};

const OWN: &[Scene] = &[
    ("windows", |app| {
        conversation(app, TurnState::Finished);
        app.buttons = Some(BUTTONS);
    }),
    ("windows-project", |app| {
        conversation(app, TurnState::Finished);
        spent(app);
        app.buttons = Some(BUTTONS);
    }),
    ("mac", |app| {
        conversation(app, TurnState::Finished);
        app.lights = Some(LIGHTS);
    }),
    ("mac-project", |app| {
        conversation(app, TurnState::Finished);
        spent(app);
        app.lights = Some(LIGHTS);
    }),
    ("mac-collapsed", |app| {
        conversation(app, TurnState::Finished);
        app.sidebar = false;
        app.lights = Some(LIGHTS);
    }),
    ("mac-settings", |app| {
        overview(app);
        app.page = Some(Page::Appearance);
        app.lights = Some(LIGHTS);
    }),
    ("project", |app| {
        conversation(app, TurnState::Waiting);
        approval(app);
        let website = app.state.projects.values().find(|it| it.name == "website").map(|it| it.id);
        app.limit_to(website.into_iter().collect());
        app.new_thread(website);
    }),
    ("settled", |app| {
        conversation(app, TurnState::Finished);
        let done = app.state.threads.values().find(|it| it.title == "Update dependencies");
        let done = done.map(|it| it.id).expect("it is listed");
        app.state.threads.get_mut(&done).expect("it is listed").state = ThreadState::Settled;
        app.list.notice = Some(Notice::Settled(vec![done], None));
        app.list.settled = true;
    }),
    ("windows-settings", |app| {
        overview(app);
        app.page = Some(Page::Appearance);
        app.buttons = Some(BUTTONS);
    }),
    ("windows-new", |app| {
        overview(app);
        app.buttons = Some(BUTTONS);
    }),
    ("windows-changes", |app| {
        conversation(app, TurnState::Finished);
        app.show_beside(Tab::Changes);
        app.buttons = Some(BUTTONS);
    }),
    ("steps", |app| {
        conversation(app, TurnState::Finished);
        app.chat.open_all();
    }),
    ("conversation", |app| conversation(app, TurnState::Finished)),
    ("compact", |app| compact(app, TurnState::Finished)),
    ("compact-running", |app| compact(app, TurnState::Running)),
    ("compact-failed", |app| compact(app, TurnState::Failed)),
    ("working", |app| conversation(app, TurnState::Running)),
    ("ligatures", |app| {
        conversation(app, TurnState::Finished);
        app.settings.ligatures = true;
    }),
    ("settings-notices", |app| {
        overview(app);
        app.page = Some(Page::General);
    }),
    ("settings-hours", |app| {
        overview(app);
        app.page = Some(Page::General);
        app.settings.hours = crate::settings::Hours::Twelve;
    }),
    ("toast", |app| toasts(app, &[Why::Permission])),
    ("toast-started", |app| toasts(app, &[Why::Started])),
    ("toast-done", |app| {
        conversation(app, TurnState::Finished);
        app.say_done(app.texts(app.language.as_deref()).server_removed, "files");
    }),
    ("toast-unanswered", |app| {
        conversation(app, TurnState::Finished);
        let thread = app.open.expect("the conversation is open");
        let commit = Call::Commit { thread, message: String::new(), write: true };
        for (call, sent) in [(commit, true), (Call::Push { thread }, false)] {
            app.hear(Update::Unanswered { call: Box::new(call), sent }.into());
        }
        app.hear(Update::Resumed.into());
    }),
    ("toasts", |app| toasts(app, &[Why::Failed, Why::Limit, Why::Question, Why::Done])),
    ("quit-hint", |app| {
        conversation(app, TurnState::Finished);
        app.hint_at_quitting();
    }),
    ("sure-archive", |app| {
        conversation(app, TurnState::Finished);
        app.settings.sure.archive = true;
        app.archive(app.open.expect("the conversation is open"));
    }),
    ("sure-terminal", |app| {
        terminal(app, false);
        app.close_terminal(app.terminals[0].id);
    }),
    ("settings-chat", |app| {
        overview(app);
        app.page = Some(Page::Chat);
    }),
    ("settings-browser", |app| {
        overview(app);
        app.machine.groups_off = Some(vec!["browser-logins".into()]);
        app.show_page(Page::Browser);
    }),
    ("settings-browser-more", |app| {
        overview(app);
        app.machine.groups_off = Some(vec!["browser".into(), "browser-logins".into()]);
        app.show_page(Page::Browser);
        app.settings.browsing.engine = crate::browser::wishes::Engine::Own;
        app.settings.browsing.size = crate::browser::size::Size::of(7);
        app.folds.browser = true;
    }),
    ("settings-browser-profiles", |app| {
        overview(app);
        app.machine.groups_off = Some(vec!["browser-logins".into()]);
        app.show_page(Page::Browser);
        let profile = |name: &str| crucible_proto::BrowserProfile { id: ProfileId::new(), name: name.into() };
        app.state.defaults.profiles = vec![profile("Work"), profile("Shop, signed in as a customer")];
        app.state.defaults.profile = Some(app.state.defaults.profiles[0].id);
    }),
    ("settings-diffs", |app| {
        overview(app);
        app.page = Some(Page::Diffs);
    }),
    ("attached", |app| {
        conversation(app, TurnState::Running);
        let files = [picture("Bildschirmfoto.png", (960, 600)), plain(Path::new("docs/ablauf.pdf"))];
        // A still does not wait for it, and a scene comes before the setup.
        app.pictures.start(Arc::new(|| {}));
        let _ = app.pictures.get(&files[0].path).map(|it| it.wait().is_ok());
        app.attached.insert(app.open, Attached { files: files.to_vec(), pending: 0 });
        let Some(thread) = app.open.and_then(|it| app.state.threads.get_mut(&it)) else { return };
        let text = "So sieht es danach aus.".into();
        thread.queue.push(Queued { turn: TurnId::new(), text, attachments: files.to_vec(), fresh: false });
        let thread = thread.id;
        let Some(turn) = app.state.active_turn(thread).map(|it| it.id) else { return };
        let kind = ItemKind::User {
            text: "Der Dialog steht jetzt zu weit links.".into(),
            attachments: files.to_vec(),
        };
        let item = Item { id: ItemId::new(), thread, turn, started: None, ended: None, kind };
        app.hear(Update::Event { seq: 9, event: Event::Item(item) }.into());
    }),
    ("enlarged", |app| {
        conversation(app, TurnState::Finished);
        app.pictures.start(Arc::new(|| {}));
        let image = picture("Bildschirmfoto.png", (960, 600));
        let _ = app.pictures.enlarged(&image.path).map(|it| it.wait().is_ok());
        app.enlarge(image);
    }),
    ("enlarged-pointing", |app| {
        conversation(app, TurnState::Finished);
        app.pictures.start(Arc::new(|| {}));
        let image = picture("Bildschirmfoto.png", (960, 600));
        let _ = app.pictures.enlarged(&image.path).map(|it| it.wait().is_ok());
        app.pointing = Some(Pointing::begun(On::Picture(image.clone()), [960.0, 600.0]));
        app.enlarge(image);
    }),
    ("enlarged-drawing", |app| {
        conversation(app, TurnState::Finished);
        app.pictures.start(Arc::new(|| {}));
        let image = picture("Bildschirmfoto.png", (960, 600));
        let _ = app.pictures.enlarged(&image.path).map(|it| it.wait().is_ok());
        app.add(app.open, image.clone());
        app.enlarge(image);
        app.enlarged.iter_mut().for_each(|it| it.drawing = Some(Drawing::begun_with_all()));
    }),
    ("older", |app| {
        conversation(app, TurnState::Finished);
        let thread = app.open.expect("it is shown");
        let next = turn(thread, TurnState::Finished);
        let id = next.id;
        app.hear(Update::Event { seq: 10, event: Event::Turn(next) }.into());
        let question = "Ist der Test auch unter Windows sinnvoll?".to_owned();
        let answer = "Ja. Dort endet der Prozess genauso, ohne den Puffer zu leeren.".to_owned();
        let said =
            [ItemKind::User { text: question, attachments: Vec::new() }, ItemKind::Text { text: answer }];
        for (seq, kind) in (11..).zip(said) {
            let item = Item { id: ItemId::new(), thread, turn: id, started: None, ended: None, kind };
            app.hear(Update::Event { seq, event: Event::Item(item) }.into());
        }
    }),
    ("permission", |app| {
        conversation(app, TurnState::Waiting);
        approval(app);
    }),
    ("question", |app| {
        conversation(app, TurnState::Waiting);
        let option =
            |label: &str, description: &str| Choice { label: label.into(), description: description.into() };
        request(
            app,
            RequestKind::Question {
                questions: vec![Question {
                    header: "Cache".into(),
                    text: "Wo soll der Zwischenspeicher liegen?".into(),
                    multiple: false,
                    options: vec![
                        option("Im Projekt", "Wird mit dem Arbeitsordner gelöscht"),
                        option("Im Datenordner", "Gilt für alle Arbeitsordner"),
                    ],
                }],
            },
        );
    }),
    ("collapsed", |app| {
        conversation(app, TurnState::Running);
        app.sidebar = false;
    }),
    ("trust", |app| {
        overview(app);
        for project in app.state.projects.values_mut() {
            project.trusted = false;
        }
    }),
    ("new", overview),
    ("project-actions", |app| {
        overview(app);
        app.listed = Some(Listed::Actions);
    }),
    ("move", |app| {
        conversation(app, TurnState::Finished);
        app.moving = app.open;
    }),
    ("setup-asks", |app| setup(app, false)),
    ("setup-changed", |app| setup(app, true)),
    ("setup-edit", |app| {
        setup(app, true);
        if let Some(project) = app.project() {
            app.edit_setup(project, &mut Tx::default());
        }
    }),
    ("setup-found", |app| {
        overview(app);
        let Some(project) = app.project() else { return };
        let setup = WorktreeSetup { setup: "npm ci".into(), ..Default::default() };
        let found = FoundSetup { file: ".cursor/worktrees.json".into(), setup };
        app.setup_known(project, Known { setup: None, found: Some(found) });
        app.edit_setup(project, &mut Tx::default());
    }),
    ("setup-failed", |app| {
        conversation(app, TurnState::Finished);
        let Some(thread) = app.open else { return };
        let turn =
            Turn { error: Some(crucible_proto::SETUP_FAILED.into()), ..turn(thread, TurnState::Failed) };
        let step = Tool {
            call: "setup".into(),
            name: "setup".into(),
            class: ToolClass::Command,
            title: "cargo fetch".into(),
            input: Default::default(),
            output: "error: failed to get `rune` as a dependency\nCaused by: could not connect to server"
                .into(),
            diff: None,
            state: ToolState::Failed,
            parent: None,
            images: Vec::new(),
        };
        let words = "Prüfe, ob der Logger auch unter Windows alles schreibt.".into();
        let kinds = [ItemKind::User { text: words, attachments: Vec::new() }, ItemKind::Tool(step)];
        let items = kinds.map(|kind| Item {
            id: ItemId::new(),
            thread,
            turn: turn.id,
            started: None,
            ended: None,
            kind,
        });
        let events = [Event::Turn(turn)].into_iter().chain(items.map(Event::Item));
        for (seq, event) in (20..).zip(events) {
            app.hear(Update::Event { seq, event }.into());
        }
    }),
    ("settings-projects", |app| {
        overview(app);
        app.page = Some(Page::Projects);
    }),
    ("settings-project", |app| {
        overview(app);
        app.page = Some(Page::Projects);
        let project = app.state.projects.values().find(|it| it.name == "website").map(|it| it.id);
        app.show_scope(project);
    }),
    ("settings-project-pictures", |app| {
        overview(app);
        app.page = Some(Page::Projects);
        let project = app.state.projects.values().find(|it| it.name == "crucible");
        let (project, root) = project.map(|it| (it.id, it.root.clone())).expect("it is there");
        app.show_scope(Some(project));
        app.choose_picture(project, &mut rune::Tx::default());
        let own = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.crucible/icon.svg");
        let logo = std::path::Path::new(&root).join("assets/logo.svg");
        app.emblems.show(&logo.to_string_lossy(), Some(own.into()));
        let paths = ["assets/logo.svg", "docs/screenshot.png", "web/public/favicon.ico", "README.md"];
        app.pictures_known(TerminalPlace::Project { project }, &paths.map(str::to_owned));
    }),
    ("settings-project-setup", |app| {
        setup(app, true);
        app.page = Some(Page::Projects);
        app.show_scope(app.project());
    }),
    ("settings-repositories", tracked::settings),
    ("track-folder", tracked::adding),
    ("repositories", |app| tracked::beside(app, true)),
    ("repositories-folded", |app| tracked::beside(app, false)),
    ("repositories-changes", tracked::changes),
    ("repositories-commit", |app| {
        tracked::beside(app, true);
        let path = app.beyond.unfolded().expect("one is").to_owned();
        app.at(Some(&path), |app| app.start_commit(&mut Tx::default()));
    }),
    ("branch-off", |app| {
        conversation(app, TurnState::Finished);
        let (thread, turn) = (app.open.expect("it is shown"), app.chat.items()[0].turn);
        app.state.threads.get_mut(&thread).expect("it is open").branch = None;
        app.may_go_back(thread, Kept::Before { turn }, Some(Changes::default()));
    }),
    ("two-lines", |app| {
        conversation(app, TurnState::Waiting);
        approval(app);
        app.list.layout = Layout::after(Below::Branch);
        app.number_threads(true);
    }),
    ("one-list", |app| {
        conversation(app, TurnState::Waiting);
        approval(app);
        app.list.grouping = Grouping::State;
        app.list.snoozed = true;
        app.list.settled = true;
    }),
    ("archive", |app| {
        conversation(app, TurnState::Finished);
        let now = app.now;
        for (it, hours) in app.state.threads.values_mut().filter(|it| !it.pinned).zip([1, 5, 30, 90, 200]) {
            (it.state, it.settled) = (ThreadState::Archived, Some(now - hours * 3_600_000));
        }
        app.show_page(Page::Archive);
    }),
    ("archive-empty", |app| {
        conversation(app, TurnState::Finished);
        app.show_page(Page::Archive);
    }),
    ("search", |app| {
        conversation(app, TurnState::Finished);
        app.list.search = TextEdit::new("web");
        app.list.searched = vec!["web".into(), "dark mode".into()];
    }),
    ("search-recent", |app| {
        conversation(app, TurnState::Finished);
        app.list.searched = vec!["dark mode".into(), "csv export".into(), "login".into()];
        app.list.searches.open();
    }),
    ("search-said", |app| {
        conversation(app, TurnState::Finished);
        app.list.search = TextEdit::new("log");
        let threads: Vec<_> = app.state.threads.keys().copied().collect();
        let line = |thread: usize, text: &str| SaidLine {
            thread: threads[thread],
            item: ItemId::new(),
            text: text.into(),
            own: false,
        };
        let lines = vec![
            line(0, "…im nächsten Log geleert."),
            line(0, "Schau bitte ins Log, warum der Build abbricht."),
            line(2, "…en sich im Logger zwei Schreiber um dieselbe Datei."),
        ];
        app.hear(News::Said("log".into(), Seeker::List(Only::default()), Ok(Said { lines, cut: false })));
    }),
    ("outdated", |app| {
        overview(app);
        app.hear(Update::Met { version: "0.0.0".into(), built: None }.into());
        app.daemon.leaving = true;
    }),
    ("no-git", |app| {
        overview(app);
        let project = app.project().expect("it is chosen");
        app.repositories.insert(project, None);
    }),
    ("broken", |app| {
        let now = (app.clock)();
        let backups = vec![now - 5 * 3_600_000, now - 29 * 3_600_000, now - 53 * 3_600_000];
        let detail = "the database is damaged: *** in database main ***".into();
        app.hear(Update::Broken(Broken { cause: BrokenBy::Damage, detail, backups }).into());
    }),
    ("marked", |app| {
        overview(app);
        let threads: Vec<_> = crate::overview::listed(app).iter().map(|it| it.id).collect();
        for thread in &threads[..3] {
            app.press_thread(*thread, rune::Mods::CMD);
        }
    }),
    ("limited", |app| {
        overview(app);
        let website = app.state.projects.values().find(|it| it.name == "website").map(|it| it.id);
        let projects = website.into_iter().collect();
        app.limit(Only { projects, account: Some("claude".into()), ..Only::default() });
    }),
    ("picker-speed", |app| {
        overview(app);
        let pick = |id: &str| crucible_proto::Pick { id: id.into(), name: id.into(), detail: String::new() };
        let offer = |extra, ids: &[&str]| crucible_proto::Offer {
            extra,
            choices: ids.iter().map(|it| pick(it)).collect(),
        };
        app.accounts[0].models[0].offers = vec![
            offer(Extra::Speed, &["fast"]),
            offer(Extra::Thinking, &["off"]),
            offer(Extra::Window, &["1m"]),
        ];
        let extras = [(Extra::Speed, "fast".to_owned())].into();
        app.configure(Setup { effort: Some("high".into()), extras, ..app.setup() });
        app.pick_effort(&mut Tx::default());
    }),
    ("picker", |app| {
        overview(app);
        app.configure(Setup { effort: Some("high".into()), ..app.setup() });
        app.pick(&mut Tx::default());
    }),
    ("several-models", |app| {
        overview(app);
        app.apart = true;
        app.also = vec![(app.accounts[0].id.clone(), app.accounts[0].models[1].id.clone())];
        app.pick(&mut Tx::default());
    }),
    ("worktree", |app| {
        overview(app);
        app.apart = true;
    }),
    ("base-branch", |app| {
        overview(app);
        app.apart = true;
        app.offer(Of::Branches, &mut Tx::default());
    }),
    ("actions", |app| {
        conversation(app, TurnState::Finished);
        app.edit_own_action(None, &mut Tx::default());
    }),
    ("actions-offered", |app| {
        overview(app);
        app.page = Some(Page::Projects);
        let project = app.state.projects.values().find(|it| it.name == "website").map(|it| it.id);
        app.show_scope(project);
        offer_actions(app, project.expect("it is there"));
        app.offered_menu.open();
    }),
    ("actions-invalid", |app| {
        overview(app);
        app.page = Some(Page::Projects);
        let project = app.state.projects.values().find(|it| it.name == "website").map(|it| it.id);
        app.show_scope(project);
        app.hear(News::Declared(project.expect("it is there"), None));
    }),
    ("actions-offered-here", |app| {
        conversation(app, TurnState::Finished);
        app.info = true;
        let project = app.acts_in().expect("it has one").id;
        offer_actions(app, project);
        app.action_menu.open();
    }),
    ("action-known", |app| {
        conversation(app, TurnState::Finished);
        app.edit_own_action(Some(1), &mut Tx::default());
        if let Some(editing) = &mut app.editing {
            editing.picking = true;
        }
    }),
    ("sorting", |app| {
        overview(app);
        let second = overview::projects(app).get(1).map(|it| it.id);
        app.list.over = second.map(|it| (Row::Project(it), true));
    }),
    ("pinning", |app| {
        conversation(app, TurnState::Finished);
        let Some(project) = app.project() else { return };
        let last = overview::of_project(app, project).last().map(|it| it.id);
        app.list.dragged = last.map(Row::Thread);
        app.list.over = Some((Row::Pins, false));
    }),
    ("clone", |app| {
        overview(app);
        copying(app, "https://example.org/team/werkzeug.git", ["analyse", "harbor", "notizen"]);
    }),
    ("cloning", |app| {
        overview(app);
        app.clones = vec![Cloning {
            project: ProjectId::new(),
            name: "werkzeug".into(),
            folder: "/Projekte/werkzeug".into(),
            percent: 45,
        }];
    }),
    ("cloned", |app| {
        use crate::making::{Copying, Ended};
        overview(app);
        let of = |name: &str| Copying {
            address: format!("https://example.org/team/{name}.git"),
            folder: format!("/Projekte/{name}"),
        };
        let project = *app.state.projects.keys().next().expect("there are some");
        app.say_of_copy(of("harbor"), Ended::There(project));
        app.say_of_copy(of("notizen"), Ended::Stopped);
        app.say_of_copy(of("werkzeug"), Ended::Failed("repository 'team/werkzeug' not found".into()));
    }),
    ("palette", |app| {
        overview(app);
        app.toggle_palette(&mut Tx::default());
    }),
    ("palette-pulls", |app| {
        overview(app);
        some_pulls(app);
        looking_for(app, "pull");
    }),
    ("finding", |app| {
        conversation(app, TurnState::Finished);
        app.chat.find(&mut Tx::default());
    }),
    ("models", |app| {
        overview(app);
        app.page = Some(Page::Agents);
        app.agents.listed = app.accounts.first().map(|it| it.id.clone());
    }),
    ("palette-actions", |app| {
        conversation(app, TurnState::Finished);
        looking_for(app, ">");
    }),
    ("next-step", |app| {
        conversation(app, TurnState::Finished);
        app.leaving = Some(Leaving { found: outgoing(true), ..Leaving::default() });
    }),
    ("rewound", |app| {
        conversation(app, TurnState::Finished);
        let Some(thread) = app.thread().cloned() else { return };
        let next = turn(thread.id, TurnState::Finished);
        let said = "Schreib noch einen Test, der den Puffer überfüllt.";
        let kinds = [
            ItemKind::User { text: said.into(), attachments: Vec::new() },
            ItemKind::Text { text: "Der Test ist da und schlägt ohne die Korrektur fehl.".into() },
        ];
        let of = (thread.id, next.id);
        let items = kinds.map(|kind| {
            Event::Item(Item {
                id: ItemId::new(),
                thread: of.0,
                turn: of.1,
                started: None,
                ended: None,
                kind,
            })
        });
        let rewound = Some(crucible_proto::Rewound { turn: next.id, to: None });
        let events = [Event::Turn(next)].into_iter().chain(items);
        let events = events.chain([Event::Thread(Thread { rewound, ..thread })]);
        for (seq, event) in (20..).zip(events) {
            app.hear(Update::Event { seq, event }.into());
        }
        *app.draft_mut() = TextEdit::new(said);
    }),
    ("mention", |app| {
        conversation(app, TurnState::Finished);
        let place = app.open.map(|thread| TerminalPlace::Thread { thread });
        let paths = ["docs/log.md", "src/log/mod.rs", "src/log/tests.rs", "src/log/writer.rs", "src/main.rs"];
        app.mentionable(place.expect("a thread is open"), paths.map(str::to_owned).into());
        app.draft_mut().insert("Warum leert @log");
    }),
    ("slash", |app| {
        conversation(app, TurnState::Finished);
        let project = app.thread().and_then(|it| it.project);
        let skill = |name: &str, detail: &str| Skill {
            name: name.into(),
            detail: detail.into(),
            text: format!("/{name}"),
            switched_off: false,
            source: Some(SkillSource::Personal),
        };
        let skills = vec![
            skill("release-notes", "Writes the notes of a release from its commits\nand more"),
            skill("code-review", "Looks through the changes of a branch"),
        ];
        app.skills.insert(("claude".into(), project), skills);
        *app.draft_mut() = TextEdit::new("/");
    }),
    ("modes", |app| {
        overview(app);
        app.modes = Some(app.setup().mode);
    }),
    ("queued", queued),
    ("queued-change", |app| {
        queued(app);
        if let Some(turn) = app.last_waiting() {
            app.take_queued(turn);
        }
    }),
    ("context", |app| filled(app, Some(Part::Skills))),
    ("changed-files", changed_files),
    ("context-estimated", |app| {
        conversation(app, TurnState::Finished);
        app.toggle_context();
        app.inspected.open = Some(Part::Files);
    }),
    ("context-codex", |app| {
        filled(app, Some(Part::Rest));
        bring(app, 31, Vec::new());
    }),
    ("info", |app| {
        conversation(app, TurnState::Running);
        app.review.show(Some(Changes { patch: CHANGES.into(), cut: false, ..Changes::default() }));
        work(app);
        app.editors =
            [EditorKind::Zed, EditorKind::Code].map(|kind| Editor { kind, path: "editor".into() }).into();
        app.leaving = Some(Leaving { found: outgoing(false), ..Leaving::default() });
        app.pull = app.open.map(|it| (it, pull()));
    }),
    ("info-tasks", |app| {
        conversation(app, TurnState::Running);
        let open = app.open.expect("a thread is open");
        let project = app.state.threads[&open].project;
        let mut others: Vec<_> =
            app.state.threads.values().filter(|it| it.id != open && it.project == project).collect();
        others.sort_by(|a, b| a.title.cmp(&b.title));
        let others: Vec<_> = others.iter().take(3).map(|it| it.id).collect();
        // One gave this thread its task, the other two got theirs from it.
        app.tasks.insert(open, others[0]);
        for child in &others[1..] {
            app.tasks.insert(*child, open);
        }
        app.advised = Some([open].into());
    }),
    ("info-menu", |app| {
        conversation(app, TurnState::Running);
        app.review.show(Some(Changes { patch: CHANGES.into(), cut: false, ..Changes::default() }));
        work(app);
        app.info = true;
    }),
    ("pull-request", |app| {
        conversation(app, TurnState::Finished);
        let thread = app.open.expect("a thread is open");
        app.pull = Some((thread, pull()));
        app.buttons = Some(BUTTONS);
    }),
    ("changes", |app| {
        conversation(app, TurnState::Finished);
        app.review.show(Some(Changes { patch: CHANGES.into(), cut: false, ..Changes::default() }));
        app.show_beside(Tab::Changes);
    }),
    ("changes-viewed", |app| {
        conversation(app, TurnState::Finished);
        let changes = Some(Changes { patch: CHANGES.into(), ..Changes::default() });
        app.review.show(changes.clone());
        app.review.set_viewed(app.review.prints().iter().copied().take(1).collect());
        app.review.set_source(Source::LastTurn);
        app.review.show(changes);
        app.show_beside(Tab::Changes);
    }),
    ("comments", |app| {
        conversation(app, TurnState::Finished);
        app.review.show(Some(Changes { patch: CHANGES.into(), cut: false, ..Changes::default() }));
        app.show_beside(Tab::Changes);
        app.review.set_comments(vec![comment_on_writer(WRITER_LINE)]);
    }),
    ("comments-changed", |app| {
        conversation(app, TurnState::Finished);
        app.review.show(Some(Changes { patch: CHANGES.into(), cut: false, ..Changes::default() }));
        app.show_beside(Tab::Changes);
        // Written before the agent turned the line into what it is now.
        app.review.set_comments(vec![comment_on_writer("        writeln!(self.file, \"{text}\").unwrap();")]);
    }),
    ("changes-find", |app| {
        conversation(app, TurnState::Finished);
        app.review.show(Some(Changes { patch: CHANGES.into(), cut: false, ..Changes::default() }));
        app.show_beside(Tab::Changes);
        app.review.look_for("log");
    }),
    ("changes-files", |app| {
        conversation(app, TurnState::Finished);
        app.review.show(Some(Changes { patch: CHANGES.into(), cut: false, ..Changes::default() }));
        app.show_beside(Tab::Changes);
        app.review.set_aside(Aside { tree: true, ..Aside::default() });
    }),
    ("changes-source", |app| {
        conversation(app, TurnState::Finished);
        app.review.show(Some(Changes { patch: CHANGES.into(), cut: false, ..Changes::default() }));
        app.show_beside(Tab::Changes);
        app.review.open_sources();
    }),
    ("changes-choice", |app| {
        compared(app);
        app.review.open_sources();
    }),
    ("changes-commit", |app| {
        compared(app);
        let commit = Commit {
            id: "4be1f0c29a7d3e5586f1".into(),
            title: "Leert den Puffer beim Beenden".into(),
            credits_agent: false,
        };
        app.choose_changes(Source::Commit(commit));
        app.review.show(Some(Changes { patch: CHANGES.into(), cut: false, ..Changes::default() }));
    }),
    ("changes-against", |app| {
        compared(app);
        app.compared_to.insert(app.open.expect("it is shown"), "origin/main".into());
        app.toggle_against(&mut Tx::default());
    }),
    ("changes-shared", |app| {
        conversation(app, TurnState::Finished);
        let thread = app.open.expect("it is shown");
        app.state.turns.get_mut(&thread).expect("it has one").shared = true;
        app.choose_changes(Source::LastTurn);
        app.review.show(Some(Changes { patch: CHANGES.into(), cut: false, ..Changes::default() }));
        app.show_beside(Tab::Changes);
    }),
    ("changes-split", |app| {
        conversation(app, TurnState::Finished);
        app.review.show(Some(Changes { patch: CHANGES.into(), cut: true, ..Changes::default() }));
        app.review.set_split(true);
        app.show_beside(Tab::Changes);
        (app.sidebar, app.panel.wide) = (false, Some(760.0));
    }),
    ("files", |app| files(app, None)),
    ("file", |app| files(app, Some("src/log/writer.rs"))),
    ("file-table", |app| {
        let line = |it: usize| format!("{it},\"Müller, Anna\",{}.5,Berlin,,ok\n", it * 37 % 101);
        let lines: String = (1..=400).map(line).collect();
        written(
            app,
            "tests/readings.csv",
            &format!("id,name,value,place,,\"what was said about it\"\n{lines}"),
        );
    }),
    ("file-diagram", |app| {
        let source = "flowchart LR\n  Editor --> Queue[Write queue]\n  Queue -->|online| Server\n  Queue -->|offline| Disk";
        written(app, "docs/sync.mmd", source);
    }),
    ("file-newer", |app| {
        files(app, None);
        let mine = Edit { text: WRITER.replace("8 * 1024", "4 * 1024"), version: "1".into(), saving: None };
        app.files.set_edits([("src/log/writer.rs".to_owned(), mine)].into());
        app.open_file("src/log/writer.rs", None, &mut Tx::default());
        let content = Content::Text { text: WRITER.into(), version: "2".into() };
        app.hear(News::File(app.open.expect("just opened"), "src/log/writer.rs".into(), 0, Ok(content)));
    }),
    ("files-menu", |app| {
        files(app, None);
        app.files.close();
        app.files.open_menu("src/main.rs", PointerPress { x: 820.0, y: 250.0 });
    }),
    ("file-image", |app| {
        files(app, None);
        let image = picture("Bildschirmfoto.png", (960, 600)).path;
        app.pictures.start(Arc::new(|| {}));
        let _ = app.pictures.large(Path::new(&image), "1").map(|it| it.wait().is_ok());
        // Its full path, since the folder of the thread is made up.
        app.open_file(&image, None, &mut Tx::default());
        let content = Content::Binary { bytes: 1, version: "1".into() };
        app.hear(News::File(app.open.expect("just opened"), image, 0, Ok(content)));
    }),
    ("file-markdown", |app| {
        let image = picture("Aufbau.png", (640, 280)).path;
        app.pictures.start(Arc::new(|| {}));
        let _ = app.pictures.get(&image).map(|it| it.wait().is_ok());
        written(app, "docs/aufbau.md", &previews::plan(&image));
        app.files.set_habits(Habits { rendered: true, ..app.files.habits() });
    }),
    ("file-drawing", previews::drawing),
    ("file-gone", |app| {
        files(app, None);
        app.open_file("docs/gone.md", None, &mut Tx::default());
        let thread = app.open.expect("just opened");
        app.hear(News::File(thread, "docs/gone.md".into(), 0, Err(Reason::NoFile.into())));
    }),
    ("file-outside", |app| {
        written(
            app,
            previews::OUTSIDE,
            "# Notes\n\nWhat the export of March said:\n\n- 412 orders\n- 3 returns\n",
        );
    }),
    ("folder-outside", |app| {
        files(app, None);
        let folder = previews::OUTSIDE.trim_end_matches("/notes.md");
        app.go_to_folder(folder, &mut Tx::default());
        app.files.read(folder, Err(Reason::IsFolder.into()));
    }),
    ("file-outside-afar", |app| {
        previews::afar(app);
        app.open_file("/home/user/notes.md", None, &mut Tx::default());
    }),
    ("files-unlisted", |app| {
        files(app, None);
        app.files.close();
        app.files.not_listed(Reason::NoFolder.into());
    }),
    ("file-afar", |app| {
        previews::afar(app);
        let path = previews::open_afar(app, "docs/board.png");
        let image = std::fs::read(picture("Bildschirmfoto.png", (960, 600)).path).expect("it was just made");
        app.afar.bring(&path, Ok(&image));
        app.pictures.start(Arc::new(|| {}));
        let file = app.file_here(&path, Some("1"), crate::afar::OPENED).expect("it is here");
        let _ = app.pictures.large(&file, "1").map(|it| it.wait().is_ok());
    }),
    ("file-coming", |app| {
        previews::afar(app);
        let path = previews::open_afar(app, "docs/walkthrough.mp4");
        app.afar.went(&path, 12_400_000, 41_000_000);
    }),
    ("file-unfetched", |app| {
        previews::afar(app);
        // Not a PDF: that is for another program on Linux, so nothing is brought here.
        let path = previews::open_afar(app, "docs/interview.wav");
        app.afar.bring(&path, Err(Failure::from(Reason::NoFile).into()));
    }),
    ("file-sound", |app| previews::open(app, "interview.wav", &previews::silence(83))),
    ("file-pdf", |app| previews::open(app, "report.pdf", &previews::document(3))),
    ("file-font", |app| previews::open(app, "display.ttf", crucible_theme::fonts::FILES[0])),
    ("file-notebook", |app| previews::write(app, "analysis.ipynb", &previews::notebook())),
    ("file-html", |app| previews::write(app, "index.html", "<h1>Hello</h1>")),
    ("file-unknown", |app| previews::open(app, "backup.sqlite", b"SQLite format 3")),
    ("file-film", |app| previews::open(app, "walkthrough.mp4", b"no film")),
    ("file-quote", |app| {
        files(app, Some("src/log/writer.rs"));
        app.files.mark(21..=25);
    }),
    ("file-quoted", |app| {
        files(app, Some("src/log/writer.rs"));
        app.files.mark(12..=13);
        let quote = app.files.marked().expect("lines are marked").written();
        app.files.unmark();
        let asked = app.chat.items().iter().rev().find(|it| matches!(it.kind, ItemKind::User { .. }));
        let asked = asked.expect("it was asked").clone();
        let kind = ItemKind::User { text: format!("{quote} Why is this needed?"), attachments: Vec::new() };
        let more = Item { id: ItemId::new(), kind, ..asked };
        app.hear(Update::Event { seq: 9, event: Event::Item(more) }.into());
        app.rewrite(format!("And {quote} on a slow disk?"));
    }),
    ("file-find", |app| {
        files(app, Some("src/log/writer.rs"));
        app.files.look_for("self", &mut Tx::default());
    }),
    ("files-found", |app| {
        files(app, None);
        app.files.close();
        app.files.look_everywhere("log");
        let line = |path: &str, line, text: &str| FoundLine {
            path: path.into(),
            line,
            text: text.into(),
            marks: text.to_lowercase().match_indices("log").map(|(at, it)| at..at + it.len()).collect(),
        };
        let lines = vec![
            line("docs/aufbau.md", 12, "Der Logger schreibt in Blöcken und leert sie am Ende."),
            line("src/log/mod.rs", 3, "pub mod writer; // the only one who touches the log"),
            line("src/log/mod.rs", 41, "let log = Writer::open(folder.join(\"app.log\"))?;"),
            line("src/main.rs", 1, "use crate::log::Writer;"),
            line("src/main.rs", 5, "let log = Writer::open(\"app.log\");"),
            line("src/main.rs", 6, "ExitCode::from(run(&log))"),
        ];
        let found = crucible_proto::Found { lines, cut: true, invalid: false };
        app.files.found("log".into(), Default::default(), found);
    }),
    ("files-wide", |app| {
        files(app, Some("src/log/writer.rs"));
        (app.sidebar, app.panel.wide) = (false, Some(760.0));
    }),
    ("terminal", |app| terminal(app, false)),
    ("terminal-tabs", |app| terminal_tabs(app)),
    ("terminal-new", |app| {
        terminal_tabs(app);
        let program = |id: &str, name: &str, agent| Program { id: id.into(), name: name.into(), agent };
        app.programs = vec![
            program("zsh", "Zsh", false),
            program("bash", "Bash", false),
            program("claude", "Claude Code", true),
            program("codex", "Codex", true),
        ];
        app.strip.adding.open();
    }),
    ("terminal-split", |app| {
        terminal(app, false);
        let (one, other) = (app.terminals[0].id, app.terminals[1].id);
        let both = Group { ids: vec![one, other], active: other, stacked: false };
        app.racks = vec![Rack::of_groups(app.terminals[0].place, vec![both], Vec::new())];
        app.look_at_terminal();
        write(app, one, &on_screen());
        let output = "\x1b[1;32m➜\x1b[0m \x1b[36mlogger\x1b[0m tail -f app.log\r\nstarted\r\nlistening\r\n";
        write(app, other, output);
    }),
    ("terminal-find", |app| {
        terminal(app, false);
        let shown = app.terminals[0].id;
        app.seen.pane_mut(shown).expect("it is seen").look_for("log");
    }),
    ("terminal-ended", |app| terminal(app, true)),
    ("gallery", |app| {
        overview(app);
        app.gallery = true;
    }),
    ("fonts", |app| {
        overview(app);
        app.show_page(crate::settings::Page::Appearance);
        app.settings.code_font = crate::typefaces::Typeface(Some("Consolas"));
        app.typefaces.open[0].step(rune_kit::headless::ComboboxEvent::Toggle { current: None });
    }),
    ("settings", |app| {
        overview(app);
        app.page = Some(Page::Appearance);
    }),
    ("theme-cloudbreaker", |app| {
        harbor::show(app, "Sync offline edits on reconnect");
        app.settings.theme = themes::both(Named::Cloudbreaker);
    }),
    ("theme-cloudbreaker-bright", |app| {
        harbor::show(app, "Sync offline edits on reconnect");
        app.settings.theme = themes::both(Named::CloudbreakerBright);
    }),
    ("theme-aurora", |app| {
        harbor::show(app, "Sync offline edits on reconnect");
        app.settings.theme = themes::both(Named::Aurora);
    }),
    ("theme-carina", |app| {
        harbor::show(app, "Sync offline edits on reconnect");
        app.settings.theme = themes::both(Named::Carina);
    }),
    // Two of the contrast themes of Windows 11: "Night sky" and "Desert".
    ("contrast-night", |app| {
        conversation(app, TurnState::Finished);
        app.contrast = Some(contrast(0x000000, 0xffffff, 0xd6b4fd, 0x2b2b2b, 0xffee32));
    }),
    ("contrast-desert", |app| {
        conversation(app, TurnState::Finished);
        app.contrast = Some(contrast(0xfffaef, 0x3d3d3d, 0x903909, 0xfff5e3, 0x202020));
    }),
    ("theme-own", |app| {
        overview(app);
        app.page = Some(Page::Appearance);
        app.new_theme(true);
    }),
    ("theme-all", |app| {
        conversation(app, TurnState::Finished);
        app.settings.theme = themes::both(Named::Iris);
        app.copy_theme(themes::Choice::Named(Named::Iris), true, &crucible_kit::ENGLISH);
    }),
    ("theme-mixing", |app| {
        conversation(app, TurnState::Finished);
        app.new_theme(true);
        app.mix(crucible_theme::Role::Accent);
    }),
    ("theme-variants", |app| {
        overview(app);
        app.page = Some(Page::Appearance);
        collection(app);
        app.choose_variant(3, true);
    }),
    ("theme-variants-remove", |app| {
        overview(app);
        app.page = Some(Page::Appearance);
        collection(app);
        app.ask_to_remove(1);
    }),
    ("theme-add", |app| {
        overview(app);
        app.page = Some(Page::Appearance);
        app.themes.adding = Some(themes::Adding::default());
    }),
    ("theme-search", |app| {
        overview(app);
        app.page = Some(Page::Appearance);
        collection(app);
        let found = [
            (
                "demo",
                "Quiet",
                "Six calm themes, two of them light, that go easy on the eyes in the evening.",
                1,
            ),
            ("ada", "Harbor Lights", "Blue greys with a warm accent.", 48_210),
            ("northwind", "Paper & Ink", "", 1_250_000),
            (
                "a-publisher-with-a-long-name",
                "A theme whose name is far too long for the card it is shown on",
                "It also says far more about itself than there is room for: where its colors come from, which editors it was made for, and who has helped with it over the years.",
                7,
            ),
        ];
        let found = found.map(|(by, name, about, count)| themes::Extension::still(by, name, about, count));
        let search = themes::Search::still("quiet", found.into());
        app.themes.adding = Some(themes::Adding::seeking(search));
    }),
    ("theme-search-nothing", |app| {
        overview(app);
        app.page = Some(Page::Appearance);
        let search = themes::Search::still("qwertz", Vec::new());
        app.themes.adding = Some(themes::Adding::seeking(search));
    }),
    ("theme-add-wrong", |app| {
        overview(app);
        app.page = Some(Page::Appearance);
        app.themes.adding = Some(themes::Adding::of(&THEME.replace("\"canvas\"", "\"window\"")));
        app.take_theme(&crucible_kit::ENGLISH);
    }),
    ("theme-add-twin", |app| {
        overview(app);
        app.page = Some(Page::Appearance);
        for _ in 0..2 {
            app.themes.adding = Some(themes::Adding::of(THEME));
            app.take_theme(&crucible_kit::ENGLISH);
        }
    }),
    ("start", |app| {
        welcome(app);
        app.accounts[1].problem = Some("Codex is not signed in".into());
        app.accounts[1].signed_out = true;
        let known =
            |root: &str, repository: Option<&str>, agents: &[&str], threads, days: Time| KnownProject {
                root: root.into(),
                agents: agents.iter().map(|it| it.to_string()).collect(),
                threads,
                latest: Some(NOW - days * 24 * 60 * MINUTE),
                git: !root.contains("notizen"),
                repository: repository.map(Into::into),
            };
        let crucible = Some("github.com/example/crucible");
        app.projects_found(Ok(vec![
            known("/code/crucible", crucible, &["Claude Code", "Codex"], 42, 1),
            known("/code/crucible-next", crucible, &["Codex"], 3, 6),
            known("/code/notizen", None, &["Codex"], 1, 12),
            known("/code/website", None, &["Claude Code"], 7, 3),
            known("/code/versuch", None, &["Claude Code"], 1, 45),
        ]));
        app.start.reviewing = true;
    }),
    ("start-empty", |app| {
        welcome(app);
        app.accounts.retain(|it| it.missing || it.id == "opencode");
        app.accounts.iter_mut().for_each(|it| it.missing = true);
    }),
    ("shortcuts", |app| {
        overview(app);
        app.page = Some(Page::Shortcuts);
    }),
    ("shortcuts-condition", |app| {
        overview(app);
        app.page = Some(Page::Shortcuts);
        app.binding = crate::shortcuts::Binding::with_condition();
    }),
    ("shortcuts-new", |app| {
        overview(app);
        app.page = Some(Page::Shortcuts);
        app.shortcuts = serde_json::from_str(
            r#"[{ "key": "mod+shift+k", "command": "commandPalette.toggle" }, { "key": "mod+o", "command": "editor.openFavorite", "when": "false" }]"#,
        )
        .expect("shortcuts of a scene");
        app.binding = crate::shortcuts::Binding::with_new();
    }),
    ("team-templates", |app| {
        overview(app);
        app.page = Some(Page::Teams);
        use crucible_proto::ModelClass::{Cheap, Local, Medium, Strong};
        let template = |name: &str, project, base, workers, advisor_elsewhere| crucible_proto::TeamTemplate {
            name: name.into(),
            project,
            base,
            workers,
            advisor_elsewhere,
        };
        let templates = vec![
            template("Nachts lokal", None, crucible_proto::Team::Frugal, [Local, Local, Local, Cheap], false),
            template(
                "Sorgfältig",
                app.project(),
                crucible_proto::Team::Thorough,
                [Cheap, Medium, Medium, Strong],
                true,
            ),
        ];
        app.hear(News::Templates(Ok(templates)));
    }),
    ("agents", |app| {
        overview(app);
        app.page = Some(Page::Agents);
        more_accounts(app);
        let account = app.accounts[0].id.clone();
        app.hear(News::AccountTasks([(account.clone(), 2)].into()));
        let classes = app.accounts[0].models.iter().zip(crucible_proto::ModelClass::ALL);
        let classes = classes.map(|(model, class)| crucible_proto::ClassModel {
            account: account.clone(),
            model: model.id.clone(),
            class,
        });
        app.hear(News::ModelClasses(classes.collect()));
        let server = |name: &str, state, tools: &[&str], problem: Option<&str>| Server {
            name: name.into(),
            state,
            tools: tools.iter().map(|it| (*it).into()).collect(),
            problem: problem.map(Into::into),
            switched_off: false,
        };
        let servers = vec![
            server("docs", ServerState::Ready, &["search", "read_page"], None),
            server("linear", ServerState::SignIn, &[], None),
            server("postgres", ServerState::Failed, &[], Some("spawn npx ENOENT")),
            Server { switched_off: true, ..server("browser", ServerState::Off, &[], None) },
        ];
        let skill = |name: &str, detail: &str| Skill {
            name: name.into(),
            detail: detail.into(),
            text: format!("/{name}"),
            switched_off: false,
            source: Some(SkillSource::Personal),
        };
        let skills = vec![skill("release-notes", "Writes the notes of a release"), skill("review", "")];
        let plugin = |name: &str, off| crucible_proto::Plugin {
            name: name.into(),
            id: format!("{name}@claude-plugins"),
            switched_off: off,
        };
        let plugins = vec![plugin("commit-helper", false), plugin("frontend-design", true)];
        app.hear(News::Skills((account, None), skills, servers, plugins));
    }),
    ("same-login", |app| {
        overview(app);
        more_accounts(app);
        let first = app.accounts[0].clone();
        let name = "Claude Code 2".to_owned();
        app.accounts.push(Account {
            same_as: Some(first.id.clone()),
            id: "claude-1".into(),
            name,
            own: true,
            ..first
        });
        app.agents.listed = Some("claude-1".into());
        app.page = Some(Page::Agents);
    }),
    ("sign-in", |app| {
        overview(app);
        app.page = Some(Page::Agents);
        more_accounts(app);
        let pane = crucible_terminal::Pane::default();
        let output = "Opening browser to sign in…\r\n\r\nPaste code here if prompted > ";
        pane.sink(|| {})(TerminalData::Start { columns: 80, rows: 20, output: output.as_bytes().to_vec() });
        let terminal = TerminalId::new();
        app.agents.signing = Some(Signing {
            home: None,
            account: "claude-work".into(),
            name: "Arbeit".into(),
            fresh: false,
            terminal,
            server: None,
            claude: false,
            pane: Some((terminal, pane)),
        });
    }),
    ("storage", |app| {
        overview(app);
        app.page = Some(Page::Storage);
        build_folders(app);
    }),
    ("storage-space", |app| {
        overview(app);
        app.page = Some(Page::Storage);
        app.folds.space = true;
        build_folders(app);
    }),
    ("storage-parts", |app| {
        overview(app);
        app.page = Some(Page::Storage);
        app.folds.space = true;
        build_folders(app);
        shared_builds(app);
    }),
    ("storage-failed", |app| {
        overview(app);
        app.page = Some(Page::Storage);
        app.folds.space = true;
        app.storage_measured(Err(Reason::NoAnswer.into()));
        app.problem = None;
    }),
    ("source-control", |app| {
        overview(app);
        let status = Status {
            version: "0.4.0".into(),
            pid: 4100,
            started: NOW - 200 * MINUTE,
            threads: 7,
            active_turns: 1,
            open_requests: 0,
            terminals: 2,
            agents_paused: false,
            tasks_at_once: 6,
            held: 0,
        };
        app.hear(News::Machine(Ok(status)));
        app.hear(News::Services(false, Ok(Vec::new())));
        servers(app, false);
        app.page = Some(Page::SourceControl);
    }),
    ("servers", |app| {
        overview(app);
        servers(app, true);
        app.hear(News::Services(false, Ok(vec![signed_in("git.harbor.dev", "anna", None)])));
        app.page = Some(Page::SourceControl);
    }),
    ("servers-secrets", |app| {
        overview(app);
        servers(app, true);
        app.secrets.stores = Some(providers::two_stores());
        app.hear(News::Services(
            false,
            Ok(vec![
                signed_in("github.com", "Anna Berg", Some("op://Private/GitHub/token")),
                signed_in("git.harbor.dev", "anna", None),
            ]),
        ));
        app.forges.open.insert("github".to_owned());
        app.page = Some(Page::SourceControl);
    }),
    ("servers-overrides", |app| ruled_servers(app)),
    ("source-control-project", |app| {
        ruled_servers(app);
        app.scope = app.state.projects.values().find(|it| it.name == "crucible").map(|it| it.id);
    }),
    ("about", |app| {
        overview(app);
        app.page = Some(Page::About);
    }),
    ("about-open", |app| {
        overview(app);
        app.notice = Some(3);
        app.page = Some(Page::About);
    }),
    ("licenses", |app| {
        overview(app);
        app.page = Some(Page::Licenses);
    }),
    ("licenses-open", |app| {
        overview(app);
        app.page = Some(Page::Licenses);
        app.licenses = crate::licenses::Licenses::searching("serde", "serde");
    }),
    ("updates", |app| {
        overview(app);
        app.updates = crate::updates::Updates::still(crate::updates::Shown::Offered);
        app.page = Some(Page::About);
    }),
    ("update-loading", |app| {
        overview(app);
        app.updates = crate::updates::Updates::still(crate::updates::Shown::Loading);
    }),
    ("update-loaded", |app| {
        overview(app);
        app.updates = crate::updates::Updates::still(crate::updates::Shown::Loaded);
    }),
    ("update-asked", |app| {
        overview(app);
        app.updates = crate::updates::Updates::still(crate::updates::Shown::Loaded);
        app.updates.asked = true;
    }),
    ("environments", |app| {
        brought(app);
        app.page = Some(Page::Environments);
    }),
    ("environments-list", |app| {
        machines(app);
        app.environments.kept.listed = true;
        app.switch_environment(&"laptop".into(), false);
        app.page = Some(Page::Environments);
    }),
    ("environments-picked", |app| {
        machines(app);
        app.environments.picked = Some(crate::environments::Node::Computer(Some("anna@server".into())));
        app.page = Some(Page::Environments);
    }),
    ("environments-old", |app| {
        machines(app);
        app.environments.kept.listed = true;
        let met = Update::Met { version: "0.0.0".into(), built: None };
        app.hear(News::Other("anna@server".into(), Box::new(met)));
        app.page = Some(Page::Environments);
    }),
    ("environments-menu", |app| {
        machines(app);
        app.environments.kept.listed = true;
        app.page = Some(Page::Environments);
        let server: crate::handing::Home = Some("anna@server".into());
        app.choose_shape(&server, Shape::Linux);
        app.environments.menus.entry(server).or_default().open();
    }),
    ("environments-lost", |app| {
        machines(app);
        app.environments.kept.listed = true;
        app.environments.diagnosed.insert("laptop".into());
        app.page = Some(Page::Environments);
    }),
    ("environments-balance", |app| {
        machines(app);
        app.environments.kept.listed = true;
        app.environments.kept.balanced = true;
        app.environments.shares = true;
        app.choose_share(&Some("anna@server".into()), Liking::Prefer);
        app.choose_share(&Some("laptop".into()), Liking::Never);
        app.page = Some(Page::Environments);
    }),
    ("access", |app| {
        brought(app);
        app.page = Some(Page::Access);
    }),
    ("local-models", |app| {
        brought(app);
        app.page = Some(Page::Local);
    }),
    ("vms", |app| {
        machines(app);
        app.page = Some(Page::Machines);
        vms(app);
    }),
    ("vm-screen", |app| {
        machines(app);
        app.page = Some(Page::Machines);
        vms(app);
        app.screen = Some(crate::screen::Screen::still(
            Some("anna@server".into()),
            Shown::Vm("builder".into()),
            still_desktop(640, 400),
        ));
    }),
    ("browser", |app| browsing(app, 600)),
    ("browser-menu", |app| {
        browsing(app, 600);
        app.browser.menu.open();
    }),
    ("browser-find", |app| {
        browsing(app, 600);
        app.browser.finds("crucible", 12, 3);
    }),
    ("browser-taken", |app| {
        browsing(app, 600);
        // One that was recorded while the next one begins.
        let file = BrowserDownload { id: "1".into(), name: "recording-1.webm".into() };
        let there = BrowserTaken::There { file, path: "/recording-1.webm".into(), film: true, cut: true };
        for taken in [there, BrowserTaken::Films] {
            let bytes = crucible_client::ScreenBytes::Bytes(BrowserSeen::Taken(taken).encode());
            crate::browser::take(bytes, &app.browser.live, |_, _, _| {});
        }
    }),
    ("browser-devices", |app| {
        browsing(app, 390);
        let size = crate::browser::size::Size::of(2);
        app.browser.view = crate::browser::View { size, ..Default::default() };
        app.browser.size = (390, 844, 1.0);
        app.browser.devices.open();
    }),
    ("browser-missing", |app| {
        browsing(app, 600);
        app.browsed(
            None,
            Err(Failure::new(FailureKind::NotFound, "no Chromium, Chrome or Edge is installed")),
        );
    }),
    ("browser-floating", |app| {
        browsing(app, 1216);
        app.float_browser();
    }),
    ("browser-floating-ways", |app| {
        browsing(app, 1216);
        app.float_browser();
        app.floating.ways = true;
    }),
    ("browser-empty", |app| {
        blank(app);
        let project = app.thread().and_then(|it| it.project);
        app.visits.note(project, "https://docs.rs/rune", "", NOW - 26 * 60 * MINUTE);
        app.visits.note(project, "http://localhost:5173/settings?tab=log", "Settings", NOW - 4 * MINUTE);
        let program = |pid, name: &str, port| Listening {
            pid,
            name: name.into(),
            ports: vec![port],
            since: NOW - 3 * MINUTE,
        };
        app.servers = vec![program(1, "node", 5173), program(2, "postgres", 5432)];
    }),
    ("browser-new", blank),
    ("browser-unreachable", |app| {
        blank(app);
        app.browser.live.lock().expect("nobody else holds it").page = crucible_proto::BrowserPage {
            url: "http://localhost:5173/settings".into(),
            failed: Some("ERR_CONNECTION_REFUSED".into()),
            ..Default::default()
        };
        app.browser.address = TextEdit::new("http://localhost:5173/settings");
    }),
    ("browser-asks", |app| {
        browsing(app, 800);
        let what = crucible_proto::Asking::Login { proxy: false, realm: "Staging".into() };
        let ask = crucible_proto::BrowserAsk { id: 1, text: "https://staging.example.com".into(), what };
        let mut live = app.browser.live.lock().expect("nobody else holds it");
        live.ask = Some(ask);
        let at = crucible_proto::BrowserPointer { x: 180.0, y: 260.0, click: false };
        live.agent = Some(crate::browser::Agent { at, since: std::time::Instant::now(), count: 0 });
    }),
    ("browser-choices", |app| {
        browsing(app, 800);
        let option = |label: &str| crucible_proto::BrowserChoice { label: label.into(), disabled: false };
        app.browser.live.lock().expect("nobody else holds it").choices =
            Some(crucible_proto::BrowserChoices {
                id: 1,
                options: ["System", "Light", "Dark"].map(option).into(),
                chosen: Some(0),
                place: [40.0, 224.0, 160.0, 44.0],
            });
    }),
    ("browser-console", |app| {
        browsing(app, 600);
        let said = |level: &str, text: &str| BrowserSaid { level: level.into(), text: text.into() };
        app.browser.live.lock().expect("nobody else holds it").said = vec![
            said("warning", "The resource /fonts/inter.woff2 was preloaded but not used"),
            said(
                "error",
                "Failed to load resource: the server responded with a status of 404 (http://localhost:5173/api/me)",
            ),
            said(
                "error",
                "TypeError: Cannot read properties of undefined (reading 'name')\n    at Settings (settings.tsx:12:20)",
            ),
        ];
        app.browser.console = true;
    }),
    ("vm-revert", |app| {
        machines(app);
        app.page = Some(Page::Machines);
        vms(app);
        let revert = crucible_proto::VmAct::Revert { snapshot: "clean".into() };
        app.vms.asking = Some((Some("anna@server".into()), "builder".into(), revert));
    }),
    ("machine-power", |app| {
        machines(app);
        app.page = Some(Page::Environments);
        app.others.powering = Some(("anna@server".into(), false));
    }),
    ("hand-over", |app| {
        machines(app);
        let Some(thread) = resting(app) else { return };
        app.open(thread);
        app.ask_to_hand_over(thread);
    }),
    ("hand-over-later", |app| {
        machines(app);
        let working = app
            .state
            .threads
            .keys()
            .copied()
            .find(|it| app.state.active_turn(*it).is_some() && app.can_hand_over(*it));
        let Some(thread) = working else { return };
        app.open(thread);
        app.ask_to_hand_over(thread);
    }),
    ("hand-over-check", |app| {
        machines(app);
        let Some(thread) = resting(app) else { return };
        app.open(thread);
        app.ask_to_hand_over(thread);
        if let Some(handing) = &mut app.handing {
            handing.step = crate::handing::Step::Packing;
        }
        let files = ["src/load.rs", "src/main.rs", "tests/load.rs"].map(String::from).to_vec();
        let parcel = crucible_proto::Parcel {
            handover: crucible_proto::HandoverId::new(),
            thread,
            title: app.state.threads[&thread].title.clone(),
            remote: None,
            branch: Some("crucible/nightly-load".into()),
            from: Some("main".into()),
            base: String::new(),
            head: String::new(),
            bundle: crucible_proto::Blob(Vec::new()),
            patch: crucible_proto::Blob(Vec::new()),
            commits: 2,
            files,
            sum: String::new(),
            story:
                "User: Measure the load at night and write it to a file.\n\nAgent: The daemon now measures \
                every five minutes and keeps a week of it in load.csv. The tests pass."
                    .into(),
            model: None,
            effort: None,
            extras: Default::default(),
        };
        app.hear(News::Hand(Ok(crucible_proto::Reply::Parcel(Box::new(parcel)))));
    }),
    ("handed-away", |app| {
        machines(app);
        let Some(thread) = resting(app) else { return };
        if let Some(it) = app.state.threads.get_mut(&thread) {
            it.gone = Some(crucible_proto::Gone {
                id: crucible_proto::HandoverId::new(),
                to: Some("anna@server".into()),
            });
        }
        app.open(thread);
    }),
    ("elsewhere", |app| {
        machines(app);
        app.open = None;
        app.project = app.state.projects.values().find(|it| it.name == "api").map(|it| it.id);
    }),
    ("machine-address", |app| {
        joining(app, Step::Wrong);
    }),
    ("machine-key", |app| {
        let prints = vec![
            "SHA256:uNiVztksCsDhcc0u9e8BrQXVUXXvOLxE1r3vLrQ5hV4 (ED25519)".into(),
            "SHA256:nThbg6kXUpJWGl7E1IGOCspRomTxdCARLviKw6E5SY8 (RSA)".into(),
        ];
        joining(app, Step::Unknown(Keys { lines: String::new(), prints }));
    }),
    ("machine-found", |app| {
        let found = Found {
            system: "linux".into(),
            machine: "riscv64".into(),
            free: Some(182_000_000_000),
            ends: true,
            ..Found::default()
        };
        joining(app, Step::Found(found));
    }),
    ("machine-folders", |app| {
        machines(app);
        app.open_palette(None, &mut Tx::default());
        app.add_on(Some("anna@server".into()), &mut Tx::default());
        let folders = ["api", "infra", "notes", "website"].map(Into::into).into();
        let folder = Folder { path: "/srv/anna".into(), above: Some("/srv".into()), folders };
        app.hear(News::Folder(Some("anna@server".into()), "~/".into(), Ok(folder)));
    }),
    ("settings-changed", |app| {
        overview(app);
        app.page = Some(Page::Appearance);
        app.settings.chat_width = crate::settings::ChatWidth::Wide;
        app.settings.slides = 200;
        app.settings.size = 110;
    }),
    ("usage", |app| {
        overview(app);
        spent(app);
        show_usage(app, Measure::Cost);
    }),
    ("limits-used", |app| {
        overview(app);
        spent(app);
        codex_limits(app);
        app.settings.shows_used = true;
        show_usage(app, Measure::Cost);
    }),
    ("limits", |app| {
        overview(app);
        spent(app);
        codex_limits(app);
        show_usage(app, Measure::Cost);
    }),
    ("limits-colors", |app| {
        overview(app);
        spent(app);
        codex_limits(app);
        harbor::colored(app);
        show_usage(app, Measure::Cost);
    }),
    ("used-up", |app| {
        conversation(app, TurnState::Finished);
        spent(app);
        codex_limits(app);
        used_up(app);
        app.buttons = Some(BUTTONS);
    }),
    ("limit-stopped", |app| {
        conversation(app, TurnState::Failed);
        limited(app, false);
    }),
    ("limit-resumes", |app| {
        conversation(app, TurnState::Failed);
        limited(app, true);
    }),
    ("settings-threads", |app| {
        overview(app);
        app.page = Some(Page::Threads);
        app.agents.care.upkeep = Some(crucible_proto::Upkeep::default());
    }),
    ("settings-threads-project", |app| {
        overview(app);
        app.page = Some(Page::Threads);
        app.scope = crate::overview::projects(app).first().map(|it| it.id);
        app.change_start(|it| it.apart = Some(true));
    }),
    ("picker-limits", |app| {
        overview(app);
        spent(app);
        codex_limits(app);
        app.pick(&mut Tx::default());
    }),
    ("usage-ask", |app| {
        overview(app);
        spent(app);
        elsewhere(app, None);
        show_usage(app, Measure::Cost);
    }),
    ("usage-elsewhere", |app| {
        overview(app);
        spent(app);
        elsewhere(app, Some(true));
        show_usage(app, Measure::Cost);
        app.spending.cause = Cause::Project;
    }),
    ("usage-effort", |app| {
        overview(app);
        spent(app);
        app.spending.cause = Cause::Effort;
        show_usage(app, Measure::Cost);
    }),
    ("windows-usage", |app| {
        overview(app);
        spent(app);
        show_usage(app, Measure::Cost);
        app.buttons = Some(BUTTONS);
    }),
    ("usage-threads", |app| {
        overview(app);
        spent(app);
        app.spending.cause = Cause::Thread;
        show_usage(app, Measure::Tokens);
    }),
    ("usage-empty", |app| {
        overview(app);
        app.hear(News::Spent(None, Ok(Spent::default())));
        show_usage(app, Measure::Cost);
    }),
    ("storage-warning", |app| {
        overview(app);
        build_folders(app);
    }),
    ("storage-delete", |app| {
        overview(app);
        app.page = Some(Page::Storage);
        app.folds.space = true;
        build_folders(app);
        app.storage.asking = true;
    }),
    ("commit", |app| {
        conversation(app, TurnState::Finished);
        app.review.show(Some(Changes { patch: CHANGES.into(), cut: false, ..Changes::default() }));
        app.show_beside(Tab::Changes);
        app.leaving = Some(Leaving { found: outgoing(false), ..Leaving::default() });
    }),
    ("commit-message", |app| {
        committing(app, false);
        if let Some(committing) = app.leaving.as_mut().and_then(|it| it.commit.as_mut()) {
            committing.message = TextEdit::new("Check the logger's buffering");
        }
    }),
    ("commit-files", |app| {
        committing(app, true);
        if let Some(leaving) = &mut app.leaving {
            (leaving.found.branch, leaving.found.onto) = (Some("main".into()), None);
        }
    }),
    ("commit-usual", |app| {
        conversation(app, TurnState::Finished);
        let found = Outgoing { branch: Some("main".into()), onto: None, ..outgoing(false) };
        app.leaving = Some(Leaving { found, asked: Some(Act::Commit(Onward::Push)), ..Leaving::default() });
    }),
    ("git-init", |app| {
        conversation(app, TurnState::Finished);
        let project = app.in_front().expect("the thread is in one");
        app.repository_known(project, None, false);
        let thread = app.open.and_then(|it| app.state.threads.get_mut(&it)).expect("it is shown");
        (thread.branch, thread.base) = (None, None);
        app.leaving = None;
    }),
    ("git-hook", |app| {
        conversation(app, TurnState::Finished);
        let way = Underway {
            hook: Some(("pre-commit".into(), NOW - 12_000)),
            said: Some("Checking src/logger.rs, src/main.rs and 14 other files with clippy".into()),
            ..Underway::default()
        };
        let doing = Some(Doing { step: commit::Step::Commit, since: NOW - 14_000 });
        app.leaving = Some(Leaving { found: outgoing(false), doing, way, ..Leaving::default() });
    }),
    ("git-behind", |app| behind(app, false)),
    ("git-apart", |app| behind(app, true)),
    ("git-detached", |app| {
        conversation(app, TurnState::Finished);
        let found = Outgoing { branch: None, remote: None, upstream: None, onto: None, ..outgoing(false) };
        app.leaving = Some(Leaving { found, ..Leaving::default() });
        app.details.git.open();
    }),
    ("publish", |app| publishing(app, |_| {})),
    ("publish-name", |app| {
        publishing(app, |it| {
            (it.step, it.more, it.name) = (publish::Step::Repository, true, TextEdit::new("ada/crucible"));
            it.problem = Some(Reason::NoPermission.into());
        });
    }),
    ("publish-done", |app| {
        publishing(app, |it| {
            it.step = publish::Step::Summary;
            it.done = Some(Published {
                name: "ada/crucible".into(),
                page: "https://github.com/ada/crucible".into(),
                remote: "origin".into(),
                branch: "main".into(),
                problem: None,
            });
        });
    }),
    ("commit-large", |app| {
        committing(app, false);
        if let Some(leaving) = &mut app.leaving {
            (leaving.found.large, leaving.found.pushed_large) = (large_files(), large_files());
        }
    }),
    ("commit-guarded", |app| {
        conversation(app, TurnState::Finished);
        app.review.show(Some(Changes { patch: CHANGES.into(), cut: false, ..Changes::default() }));
        app.show_beside(Tab::Changes);
        let guarded = Some(Guard { pulls_only: true });
        let found = Outgoing {
            branch: Some("main".into()),
            onto: None,
            beyond: Vec::new(),
            guarded,
            ..outgoing(false)
        };
        app.leaving = Some(Leaving { found, asked: Some(Act::Commit(Onward::Push)), ..Leaving::default() });
    }),
    ("pulls", |app| {
        overview(app);
        some_pulls(app);
    }),
    ("sync", |app| {
        overview(app);
        let project = app.state.projects.values().find(|it| it.name == "crucible").expect("it is there").id;
        app.new_thread(Some(project));
        app.look_at_sync();
        let tracking =
            Tracking { branch: "main".into(), upstream: Some("origin/main".into()), ahead: 2, behind: 3 };
        app.tracking_known(project, Ok(Some(tracking)), false);
    }),
    ("inbox", |app| {
        overview(app);
        inbox(app);
    }),
    ("runs", |app| {
        overview(app);
        runs(app);
    }),
    ("releases", |app| {
        overview(app);
        releases(app, 0);
    }),
    ("release", |app| {
        overview(app);
        releases(app, 1);
    }),
    ("release-form", |app| {
        overview(app);
        releases(app, 2);
    }),
    ("names", |app| {
        overview(app);
        stand(app, false);
    }),
    ("stand-files", |app| {
        overview(app);
        stand(app, true);
    }),
    ("history", |app| {
        overview(app);
        history(app);
    }),
    ("history-commit", |app| {
        overview(app);
        history(app);
        let id = HISTORY[0].0.to_owned();
        app.view_commit(id.clone());
        if let Some(project) = app.project() {
            app.commit_diff_known(
                project,
                &id,
                None,
                Ok(Changes { patch: CHANGES.into(), ..Changes::default() }),
            );
        }
    }),
    ("history-undo", |app| {
        overview(app);
        history(app);
        app.history.undoing.open();
    }),
    ("history-file", |app| {
        overview(app);
        history(app);
        app.history.file = Some("tests/log.rs".into());
    }),
    ("history-blame", |app| {
        overview(app);
        history(app);
        app.history.file = Some("src/log.rs".into());
        app.history.blaming = true;
        let project = app.history_project().expect("it is there");
        let chunk = |commit: usize, first, lines: &[&str]| crucible_proto::Blamed {
            commit: HISTORY[commit].0.into(),
            title: HISTORY[commit].1.into(),
            author: HISTORY[commit].2.into(),
            at: NOW - HISTORY[commit].3 * MINUTE,
            first,
            lines: lines.iter().map(|it| (*it).to_owned()).collect(),
        };
        let chunks = vec![
            chunk(4, 1, &["use std::io::Write;", "", "pub struct Logger {", "    out: Vec<u8>,", "}"]),
            chunk(
                0,
                6,
                &[
                    "",
                    "impl Drop for Logger {",
                    "    fn drop(&mut self) {",
                    "        let _ = std::io::stderr().write_all(&self.out);",
                    "    }",
                    "}",
                ],
            ),
        ];
        app.blame_known(project, "src/log.rs", Ok((chunks, false)));
    }),
    ("pull-next", pushed),
    ("pull-writing", |app| {
        pushed(app);
        let (title, body) =
            ("Logger beim Beenden leeren", "Die letzten Zeilen gingen beim Beenden verloren.");
        let writing = Writing { title: TextEdit::new(title), body: TextEdit::new(body), draft: false };
        app.leaving.as_mut().expect("there is something").pull = Some(writing);
    }),
    ("pull-empty", |app| {
        pushed(app);
        app.writing = Some(writes());
        app.leaving.as_mut().expect("there is something").pull = Some(Writing::default());
    }),
    ("pull-waiting", |app| {
        pushed(app);
        app.pull = app.open.map(|it| (it, pull()));
    }),
    ("pull-merging", |app| {
        pushed(app);
        app.pull = app.open.map(|it| (it, pull()));
        app.leaving.as_mut().expect("there is something").merging = Some(Merging::Squash);
    }),
    ("going-back", |app| {
        conversation(app, TurnState::Finished);
        let to = Kept::Before { turn: TurnId::new() };
        app.going_back = app.open.map(|thread| GoingBack {
            thread,
            to,
            files: touched(CHANGES),
            apart: vec!["vendor/rune".into()],
        });
    }),
    ("unsaved", |app| {
        conversation(app, TurnState::Finished);
        let lost = [".env", "notes/entwurf.md", "src/log/rotate.rs"].map(str::to_owned).to_vec();
        app.unsaved = app.open.map(|thread| Unsaved { tree: Tree::Of(thread), lost });
    }),
    ("project-menu", |app| {
        overview(app);
        let project = app.state.projects.keys().next().copied();
        app.list.project_menu = project.map(|it| (it, PointerPress { x: 180.0, y: 112.0 }));
    }),
    ("thread-menu", |app| {
        conversation(app, TurnState::Finished);
        app.list.menu = app.open.map(|it| (it, PointerPress { x: 180.0, y: 150.0 }));
    }),
];

/// A thread of this computer in a project, at rest.
fn resting(app: &App) -> Option<ThreadId> {
    let here =
        |it: &&crucible_proto::Thread| app.others.homes.of(crate::others::Thing::Thread(it.id)).is_none();
    let threads = app.state.threads.values().filter(here);
    let resting = threads.filter(|it| it.project.is_some() && app.state.active_turn(it.id).is_none());
    resting.min_by_key(|it| it.title.clone()).map(|it| it.id)
}

/// Three machines on the server: one that runs with two snapshots, one that is off, one paused.
fn vms(app: &mut App) {
    use crucible_proto::{Vm, VmState, Vms};
    let gb = 1024 * 1024 * 1024;
    let listed = vec![
        Vm {
            name: "builder".into(),
            state: VmState::Running,
            cpus: 8,
            memory: 16 * gb,
            snapshots: vec!["clean".into(), "crucible-1".into()],
            addresses: vec!["192.168.122.5".into()],
        },
        Vm {
            name: "windows-11".into(),
            state: VmState::Off,
            cpus: 4,
            memory: 8 * gb,
            snapshots: Vec::new(),
            addresses: Vec::new(),
        },
        Vm {
            name: "database".into(),
            state: VmState::Paused,
            cpus: 2,
            memory: 4 * gb,
            snapshots: Vec::new(),
            addresses: Vec::new(),
        },
    ];
    app.hear(News::Vms(Some("anna@server".into()), Ok(Vms { libvirt: Some(Ok(listed)) }), false));
    app.hear(News::Vms(None, Ok(Vms { libvirt: None }), false));
}

/// Two other computers: a server with a project of its own, and one that sleeps.
fn machines(app: &mut App) {
    if app.state.projects.is_empty() {
        overview(app);
    }
    let accounts = app.accounts.clone();
    for address in ["anna@server", "laptop"] {
        app.join_by(address, Route::Through(Vec::new()));
    }
    let (project, id) = (ProjectId::new(), ThreadId::new());
    let some = (app.state.projects.values().next(), app.state.threads.values().next());
    let (Some(mut place), Some(mut thread)) = (some.0.cloned(), some.1.cloned()) else { return };
    (place.id, place.name, place.root) = (project, "api".into(), "/srv/code/api".into());
    (thread.id, thread.project, thread.branch, thread.unread) = (id, Some(project), None, false);
    (thread.title, thread.workdir) = ("Measure the load at night".into(), place.root.clone());
    let overview = Overview { projects: vec![place], threads: vec![thread], ..Overview::default() };
    let server: Arc<str> = "anna@server".into();
    app.hear(News::Other(server.clone(), Box::new(Update::Met { version: "0.4.0".into(), built: None })));
    app.hear(News::Other(server.clone(), Box::new(Update::Snapshot { seq: 1, overview })));
    app.hear(News::OtherAccounts(server.clone(), accounts));
    let load = crucible_proto::Load {
        system: "Linux (Debian 13)".into(),
        cpu: 64,
        memory_used: 21_000_000_000,
        memory_total: 32_000_000_000,
        disk_free: 120_000_000_000,
        disk_total: 500_000_000_000,
        up: 41 * 86_400,
        wake: vec!["a8:a1:59:12:34:56".into()],
        cpus: 8,
        shape: Some(Shape::Server),
        ..Default::default()
    };
    app.hear(News::OtherLoad(server, Ok(load.clone())));
    // The laptop said once how it is woken, before it went to sleep.
    let wake = vec!["3c:7c:3f:ab:cd:ef".into()];
    app.hear(News::OtherLoad(
        "laptop".into(),
        Ok(crucible_proto::Load { system: "Windows 11".into(), wake, ..load }),
    ));
    let reason = "ssh: connect to host laptop port 22: Connection timed out".into();
    app.hear(News::Other("laptop".into(), Box::new(Update::Disconnected { reason })));
}

/// Everything the daemon says about this computer, and two others.
fn brought(app: &mut App) {
    overview(app);
    let status = Status {
        version: "0.4.0".into(),
        pid: 4100,
        started: NOW - 200 * MINUTE,
        threads: 7,
        active_turns: 1,
        open_requests: 0,
        terminals: 2,
        agents_paused: false,
        tasks_at_once: 6,
        held: 0,
    };
    app.hear(News::Machine(Ok(status)));
    let model = |name: &str, size: &str, loaded: Option<&str>| LocalModel {
        name: name.into(),
        size: size.into(),
        loaded: loaded.map(Into::into),
    };
    let local = Local {
        gpus: vec![Gpu {
            name: "NVIDIA GeForce RTX 4090".into(),
            used: 7_400,
            total: 24_564,
            busy: Some(12),
        }],
        consumers: vec![GpuConsumer { pid: 4242, name: "ollama.exe".into(), used: Some(6_100) }],
        ollama: Some(Ollama {
            version: Some("0.13.0".into()),
            models: Ok(vec![
                model("qwen2.5-coder:7b", "4.7 GB", Some("100% GPU")),
                model("llama3.2:latest", "2.0 GB", None),
            ]),
        }),
        llama_server: Some("b7120".into()),
        pulling: Some(Box::new(crucible_proto::Pulling {
            model: "phi4:14b".into(),
            status: "pulling 6a0746a1ec1a".into(),
            completed: 3_900_000_000,
            total: 9_100_000_000,
        })),
        llama_running: Some(Box::new(crucible_proto::LlamaRunning {
            start: crucible_proto::LlamaStart {
                model: "D:\\models\\qwen2.5-coder-14b-q4_k_m.gguf".into(),
                context: 16384,
                gpu_layers: 999,
                port: 8080,
                free_gpu: true,
                idle_minutes: Some(30),
            },
            pid: Some(5120),
            ended: None,
            log: vec![
                "load_tensors: offloaded 49/49 layers to GPU".into(),
                "llama_context: n_ctx = 16384".into(),
                "main: server is listening on http://127.0.0.1:8080".into(),
            ],
        })),
    };
    app.hear(News::Local(Ok(local)));
    app.hear(News::ToolGroups(vec!["models".into()], Vec::new()));
    app.hear(News::AccountTasks([("codex".to_owned(), 2)].into()));
    let program = |id: &str, name: &str, agent| Program { id: id.into(), name: name.into(), agent };
    app.programs = vec![
        program("pwsh", "PowerShell 7", false),
        program("cmd", "CMD", false),
        program("claude", "Claude Code", true),
    ];
    app.shell = Some("pwsh".into());
    machines(app);
    app.hear(News::Load(Ok(crucible_proto::Load {
        system: "Windows 11 Pro".into(),
        cpu: 12,
        memory_used: 9_800_000_000,
        memory_total: 64_000_000_000,
        disk_free: 410_000_000_000,
        disk_total: 1_000_000_000_000,
        up: 3 * 86_400 + 4_000,
        wake: vec!["a8:a1:59:12:34:56".into()],
        cpus: 24,
        shape: Some(Shape::Desktop),
        ..Default::default()
    })));
}

/// The drive of this computer has hardly any room left.
fn full(app: &mut App) {
    use crucible_proto::strain::{Drive, Need, Short, Strain};
    const GB: u64 = 1_000_000_000;
    let drive = |at: &str, label: &str, free, own| Drive {
        at: at.into(),
        label: Some(label.into()),
        free,
        total: 1000 * GB,
        own,
    };
    let since = [(Need::Disk, NOW - 5 * MINUTE)].into();
    app.settings.details.set(crate::info::items::Item::MachineLoad, true);
    app.hear(News::Load(Ok(crucible_proto::Load {
        system: "Windows 11".into(),
        cpu: 97,
        memory_used: 23_700_000_000,
        memory_total: 61_600_000_000,
        disk_free: 3 * GB,
        disk_total: 1000 * GB,
        cpus: 24,
        strain: Strain { disk: Short::Badly, cpu: Short::Somewhat, since, ..Strain::default() },
        drives: vec![drive("C:\\", "Windows", 3 * GB, true), drive("D:\\", "Archive", 640 * GB, false)],
        ..Default::default()
    })));
}

fn joining(app: &mut App, step: Step) {
    overview(app);
    app.page = Some(Page::Environments);
    app.others.joining = Some(Joining {
        said: TextEdit::new("server"),
        user: TextEdit::new("anna"),
        step,
        ..Joining::default()
    });
}

fn show_usage(app: &mut App, measure: Measure) {
    app.measure(measure);
    app.page = Some(Page::Usage);
}

/// Three months of work, more of it lately. One agent does not say what it costs.
fn spent(app: &mut App) {
    let threads: Vec<_> = app.state.threads.values_mut().collect();
    let mut turns = Vec::new();
    // The same numbers every time, so that the stills stay the same.
    let mut seed: u64 = 7;
    let mut next = |below: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % below
    };
    for (at, thread) in threads.into_iter().enumerate() {
        let priced = at != 2;
        if !priced {
            thread.account = "codex".into();
        }
        thread.model = match at {
            0 | 3 => Some("opus 5.5".into()),
            1 | 4 => Some("sonnet 5.5".into()),
            2 => Some("gpt-6.3 astra".into()),
            _ => None,
        };
        let days = [9, 30, 80, 5, 60, 20, 88][at % 7];
        for day in 0..days {
            for _ in 0..next(4) {
                let (input, output) = (2_000 + next(40_000), 300 + next(9_000));
                let (read, written) = (next(900_000), next(60_000));
                let large = thread.model.as_deref() == Some("opus 5.5");
                let price = if large { 5.0 } else { 1.0 };
                let cost =
                    (input as f64 * 3.0 + output as f64 * 15.0 + read as f64 * 0.3 + written as f64 * 3.75)
                        * price
                        / 1_000_000.0;
                let fast = large && turns.len() % 3 == 0;
                turns.push(SpentTurn {
                    thread: thread.id,
                    at: NOW - day * 24 * 60 * MINUTE - next(23 * 60) * MINUTE,
                    input,
                    output,
                    thinking: output / 3,
                    cache_read: read,
                    cache_write: written,
                    cost: priced.then_some(cost),
                    // Mostly as the thread is set, now and then harder.
                    using: Some(Using {
                        model: thread.model.clone(),
                        effort: [None, None, Some("medium"), Some("high"), Some("xhigh")][next(5) as usize]
                            .map(str::to_owned)
                            .or_else(|| thread.effort.clone()),
                        speed: fast.then(|| "fast".to_owned()),
                    }),
                    limits: Vec::new(),
                    kinds: None,
                    speeds: fast.then_some(SpeedCosts {
                        fast: cost,
                        premium: cost / 2.0,
                        ..SpeedCosts::default()
                    }),
                    counts_as: None,
                });
            }
        }
    }
    turns.sort_by_key(|it| it.at);
    // The subscription of Claude Code, as its last turn reported it: the five hours go fast, the week is fine.
    let claude =
        |turn: &&mut SpentTurn| app.state.threads.get(&turn.thread).is_some_and(|it| it.account == "claude");
    if let Some(last) = turns.iter_mut().rev().find(claude) {
        let window = |window: &str, used: f64, resets: Time| Limit {
            window: window.into(),
            lasts: None,
            used: Some(used),
            resets: Some(resets),
            warned: used > 0.8,
            reached: false,
        };
        last.limits = vec![
            window("five_hour", 0.84, NOW + 72 * MINUTE),
            window("seven_day", 0.31, NOW + 3 * 24 * 60 * MINUTE),
            window("seven_day_opus", 0.12, NOW + 3 * 24 * 60 * MINUTE),
        ];
    }
    app.hear(News::Spent(None, Ok(Spent { turns })));
}

/// What Codex said about its subscription when it was looked at, twenty minutes ago.
fn codex_limits(app: &mut App) {
    let codex = app.accounts.iter_mut().find(|it| it.id == "codex").expect("it is there");
    let window = |window: &str, minutes: Time, used: f64, resets: Time| Limit {
        window: window.into(),
        lasts: Some(minutes * MINUTE),
        used: Some(used),
        resets: Some(resets),
        warned: false,
        reached: false,
    };
    codex.limits = vec![
        window("five_hour", 300, 0.12, NOW + 4 * 60 * MINUTE),
        window("seven_day", 10_080, 0.46, NOW + 5 * 24 * 60 * MINUTE),
    ];
    codex.limits_at = Some(NOW - 20 * MINUTE);
    codex.resets = Some(ResetCredits { left: 2, expires: Some(NOW + 5 * 24 * 60 * MINUTE) });
}

/// The open thread was stopped by a limit that starts over in some hours.
fn limited(app: &mut App, resumes: bool) {
    let thread = app.open.expect("a thread is open");
    let limit = Limit {
        window: "five_hour".into(),
        lasts: Some(300 * MINUTE),
        used: Some(1.0),
        resets: Some(NOW + 170 * MINUTE),
        warned: false,
        reached: true,
    };
    let turn = app.state.turns.get_mut(&thread).expect("it has a turn");
    turn.usage = Some(crucible_proto::Usage { limits: vec![limit], ..turn.usage.take().unwrap_or_default() });
    let turn = turn.id;
    app.state.threads.get_mut(&thread).expect("it is there").resumes = Some((turn, resumes));
}

/// Claude Code has used up its five hours: its last turn said so.
fn used_up(app: &mut App) {
    let turns = &mut app.spending.here.known.as_mut().expect("spent first").1;
    let claude = turns.iter_mut().rev().find(|it| !it.limits.is_empty()).expect("a turn said its limits");
    let five = claude.limits.iter_mut().find(|it| it.window == "five_hour").expect("it has five hours");
    five.used = Some(1.0);
    five.reached = true;
}

/// What two agents did without Crucible, if their records may be read.
fn elsewhere(app: &mut App, allowed: Option<bool>) {
    let root =
        app.state.projects.values().find(|it| it.name == "crucible").expect("it is there").root.clone();
    let records = [("claude", "~/.claude/projects"), ("codex", "~/.codex/sessions")];
    let records = records.map(|(account, folder)| Records {
        account: account.into(),
        folders: vec![folder.into()],
        allowed,
    });
    let one = |hours: Time, account: &str, model: &str, folder: &str, size: u64| Use {
        account: account.into(),
        at: NOW - hours * 60 * MINUTE,
        model: model.into(),
        effort: (account == "codex").then(|| "high".into()),
        folder: Some(folder.into()),
        turns: 3,
        input: size * 2_000,
        output: size * 900,
        thinking: size * 300,
        cache_read: size * 90_000,
        cache_write: size * 5_000,
        cost: Some(size as f64 * 0.7),
        sessions: vec![hours],
        kinds: None,
        speeds: None,
    };
    let uses = vec![
        one(100, "claude", "claude-opus-5-5", &root, 30),
        one(60, "codex", "gpt-6.2-sol", "/code/werkstatt", 14),
        one(30, "claude", "claude-sonnet-5-5", "/code/werkstatt", 9),
        one(4, "claude", "claude-opus-5-5", &root, 12),
    ];
    let uses = if allowed == Some(true) { uses } else { Vec::new() };
    app.hear(News::Elsewhere(None, Ok(Elsewhere { records: records.to_vec(), uses })));
}

/// Several threads work in the project's own folder, and each put its builds in one of its own.
fn shared_builds(app: &mut App) {
    let project = app.state.projects.values().find(|it| it.name == "crucible").expect("it is there").clone();
    let threads = app.state.threads.values().filter(|it| it.project == Some(project.id));
    let threads: Vec<_> = threads.map(|it| it.id).collect();
    let path = format!("{}/target", project.root);
    let part = |name: &str, gigabytes: u64, days: Time, threads: &[ThreadId]| BuildPart {
        path: format!("{path}/{name}"),
        threads: threads.to_vec(),
        bytes: gigabytes * 1_000_000_000,
        used: Some(NOW - MINUTE * (60 * 24 * days + 9)),
        kept: None,
    };
    let mut parts = vec![
        part("alt", 149, 0, &threads),
        part("debug", 137, 1, &threads[..1]),
        part("try", 46, 8, &[]),
        part("release", 3, 4, &threads[threads.len() - 1..]),
    ];
    parts[1].kept = Some(Reason::Building.into());
    let folder = BuildFolder {
        path,
        owner: project.root,
        project: Some(project.id),
        threads,
        bytes: 336_400_000_000,
        used: Some(NOW - MINUTE * 9),
        changed: false,
        kept: Some(Reason::Working.into()),
        parts,
    };
    let folders = app.storage.folders.get_or_insert_default();
    app.storage.chosen = [folder.parts[2].path.clone()].into();
    folders.insert(0, folder);
}

fn build_folders(app: &mut App) {
    let project = app.state.projects.values().find(|it| it.name == "crucible").expect("it is there").clone();
    let threads = app.state.threads.values_mut().filter(|it| it.project == Some(project.id));
    let mut folders = Vec::new();
    for (index, thread) in threads.enumerate() {
        thread.branch = Some(format!("crucible/{index}"));
        let owner = format!("/data/worktrees/crucible-{index}");
        folders.push(BuildFolder {
            path: format!("{owner}/target"),
            owner,
            project: Some(project.id),
            threads: vec![thread.id],
            bytes: 31_400_000_000 / (index as u64 + 1),
            used: Some(NOW - MINUTE * 700 * (index as Time + 1)),
            changed: false,
            kept: (index == 1).then(|| Reason::Building.into()),
            parts: Vec::new(),
        });
    }
    folders.push(BuildFolder {
        path: format!("{}/node_modules", project.root),
        owner: project.root,
        project: Some(project.id),
        threads: Vec::new(),
        bytes: 6_200_000_000,
        used: Some(NOW - MINUTE * 5),
        changed: true,
        kept: None,
        parts: Vec::new(),
    });
    folders.push(BuildFolder {
        path: "/data/worktrees/website-1f2e3d4c/target".into(),
        owner: "/data/worktrees/website-1f2e3d4c".into(),
        project: None,
        threads: Vec::new(),
        bytes: 840_000_000,
        used: Some(NOW - MINUTE * 60 * 24 * 40),
        changed: false,
        kept: None,
        parts: Vec::new(),
    });
    let news = |name: &str, hours: Time, bytes, kept: Option<Reason>| Tidied {
        at: NOW - hours * 60 * MINUTE,
        path: format!("/data/worktrees/{name}"),
        bytes,
        kept: kept.map(Failure::from),
    };
    let tidied = vec![
        news("website-7c1e09aa/node_modules", 5, 0, Some(Reason::Changed)),
        news("crucible-41d2b7f0/target", 5, 12_300_000_000, None),
    ];
    let states =
        SavedStates { count: 214, oldest: Some(NOW - MINUTE * 60 * 24 * 26), kept: 2, bytes: 86_000_000 };
    let worktrees = folders.iter().filter(|it| it.owner.starts_with("/data")).map(|it| Worktree {
        path: it.owner.clone(),
        project: it.project,
        threads: it.threads.clone(),
        bytes: it.bytes + 48_000_000,
        used: it.used,
    });
    let worktrees = worktrees.collect();
    let (database, attachments) = (182_000_000, 24_000_000);
    let own = OwnData { database, backups: 540_000_000, attachments, folders: 3_000_000, logs: 1_200_000 };
    let (at, free) = (Some((app.clock)()), Some(212_000_000_000));
    let cleared = Cleared { at: NOW - 5 * 60 * MINUTE, removed: 1, kept: 1, bytes: 12_300_000_000 };
    let cleared = Some(Box::new(cleared));
    let measured = Measured { at, folders, worktrees, own, free, tidied, cleared, states };
    app.hear(News::Storage(Ok(measured)));
}

fn pull() -> Pull {
    let checks = Checks { passed: 3, failed: 1, pending: 0 };
    let url = "https://github.com/example/crucible/pull/42".into();
    Pull {
        number: 42,
        title: "Show the pull request".into(),
        url,
        state: PullState::Open,
        checks,
        ended: None,
        base: "main".into(),
        head: "c0ffee".into(),
        conflicts: false,
        branch: "fix/logger-flush".into(),
        author: "ada".into(),
        updated: NOW - 12 * MINUTE,
        added: 48,
        removed: 9,
        ..Pull::default()
    }
}

pub fn remark_on_line() -> crucible_diff::Comment {
    crucible_diff::Comment {
        path: "src/log/writer.rs".into(),
        removed: false,
        from: 17,
        to: 17,
        code: "let _ = writeln!(self.file, \"{text}\").and_then(|()| self.file.flush());".into(),
        text: "Does this slow down long logs?".into(),
    }
}

/// The address of a job of GitHub Actions.
const JOB: &str = "https://github.com/example/fetchd/actions/runs/101/job/202";

/// Id, title, author, minutes ago and the branches and tags at it, the newest first.
pub const HISTORY: [(&str, &str, &str, Time, &[&str]); 5] = [
    (
        "9f3c2a17d0b4e8c61a2f5d9b3e7c0a4f6b8d1e23",
        "Logger beim Beenden leeren",
        "Moritz",
        25,
        &["main", "origin/main"],
    ),
    ("4b1e8d02c7a95f3e6d0b2c4a8e1f7d3b5c9a0e66", "Bilder im Verlauf anzeigen", "Moritz", 180, &[]),
    (
        "c7d5a3e91f0b8c2d4e6a7b9f1c3e5d7a9b0c2e48",
        "Pfade unter Windows vergleichen",
        "Moritz",
        1_500,
        &["v0.4.0"],
    ),
    ("1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d", "Serve our own fonts", "Moritz", 3_000, &[]),
    ("e0f1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3", "Erste Fassung", "Moritz", 9_000, &["v0.1.0"]),
];

fn history(app: &mut App) {
    let project = app.state.projects.values().find(|it| it.name == "crucible").expect("it is there").id;
    app.new_thread(Some(project));
    app.show_graph(crate::graph::Shown::This);
    app.list_on_page(Listed::History);
    // The newest merges a branch that began before the second.
    const PARENTS: [&[usize]; 5] = [&[1, 2], &[3], &[3], &[4], &[]];
    let commits = HISTORY
        .iter()
        .zip(PARENTS)
        .map(|((id, title, author, minutes, refs), parents)| Logged {
            id: (*id).into(),
            title: (*title).into(),
            author: (*author).into(),
            at: NOW - minutes * MINUTE,
            refs: refs.iter().map(|it| (*it).to_owned()).collect(),
            tags: refs.iter().filter(|it| it.starts_with('v')).map(|it| (*it).to_owned()).collect(),
            parents: parents.iter().map(|it| HISTORY[*it].0.to_owned()).collect(),
        })
        .collect();
    app.history_known(project, None, Ok(commits));
    let steps = [("commit: Logger beim Beenden leeren", 1, 25), ("pull: Fast-forward", 3, 180)];
    let steps = steps
        .iter()
        .map(|(what, before, minutes)| crucible_proto::Step {
            before: HISTORY[*before].0.into(),
            what: (*what).into(),
            at: NOW - minutes * MINUTE,
        })
        .collect();
    app.steps_known(project, Ok(steps));
}

fn inbox(app: &mut App) {
    let project = app.state.projects.values().find(|it| it.name == "crucible").map(|it| it.id);
    app.board = Some(crate::way::Board::Inbox);
    let notice = |id: &str, why, kind, title: &str, repository: &str, number, minutes: Time, unread| {
        crucible_proto::Notice {
            id: id.into(),
            unread,
            why,
            kind,
            title: title.into(),
            repository: repository.into(),
            project: project.filter(|_| repository.ends_with("/crucible")),
            number,
            updated: Some(NOW - minutes * MINUTE),
            url: String::new(),
        }
    };
    let all = vec![
        notice(
            "1",
            crucible_proto::NoticeWhy::ReviewRequested,
            crucible_proto::NoticeKind::PullRequest,
            "Keep the sidebar width per window",
            "anna/crucible",
            Some(58),
            6,
            true,
        ),
        notice(
            "2",
            crucible_proto::NoticeWhy::Mention,
            crucible_proto::NoticeKind::Issue,
            "The sidebar cannot be moved on Linux",
            "anna/crucible",
            Some(52),
            40,
            true,
        ),
        notice(
            "3",
            crucible_proto::NoticeWhy::Checks,
            crucible_proto::NoticeKind::Other,
            "CI failed for fix/logger-flush",
            "anna/crucible",
            None,
            95,
            false,
        ),
        notice(
            "4",
            crucible_proto::NoticeWhy::Watching,
            crucible_proto::NoticeKind::Release,
            "v2.4.0",
            "jonas/website",
            None,
            60 * 26,
            false,
        ),
    ];
    app.inbox_known(false, false, Ok(all));
}

/// The runs of the workflows, the failed one unfolded with the log of its failed job.
fn runs(app: &mut App) {
    let project = app.state.projects.values().find(|it| it.name == "crucible").expect("it is there").id;
    app.new_thread(Some(project));
    app.listed = Some(Listed::Runs);
    app.look_at_runs();
    let hours = |it: Time| Some(NOW - it * 60 * MINUTE);
    let run = |id, title: &str, workflow: &str, branch: &str, event: &str, state, at| Run {
        id,
        workflow: workflow.into(),
        title: title.into(),
        branch: branch.into(),
        event: event.into(),
        state,
        at,
        url: "https://example.org/runs".into(),
    };
    let all = vec![
        run(
            104,
            "Flush the logger on exit",
            "CI",
            "fix/logger-flush",
            "pull_request",
            RunState::Running,
            hours(0),
        ),
        run(
            103,
            "Flush the logger on exit",
            "CI",
            "fix/logger-flush",
            "pull_request",
            RunState::Failed,
            hours(1),
        ),
        run(102, "Sidebar and history", "CI", "main", "push", RunState::Passed, hours(3)),
        run(101, "v0.4.0", "Release", "v0.4.0", "push", RunState::Cancelled, hours(26)),
    ];
    app.runs_known(project, Ok(all));
    app.unfold_run(103);
    let step = |name: &str, state| (name.to_owned(), state);
    let detail = RunDetail {
        jobs: vec![
            Job {
                name: "Daemon and CLI (windows-latest)".into(),
                state: RunState::Failed,
                url: JOB.into(),
                steps: vec![
                    step("Checkout", RunState::Passed),
                    step("Test", RunState::Failed),
                    step("Upload the logs", RunState::Skipped),
                ],
            },
            Job {
                name: "Daemon and CLI (macos-latest)".into(),
                state: RunState::Passed,
                url: String::new(),
                steps: Vec::new(),
            },
            Job { name: "Rules".into(), state: RunState::Passed, url: String::new(), steps: Vec::new() },
        ],
    };
    app.run_detail_known(project, 103, Ok(detail));
    let log = "Test\nthread 'log::flushes_on_exit' panicked at src/log.rs:42:9:\nthe last line is missing\nError: Process completed with exit code 101.";
    app.runs.log = Some((JOB.into(), Some(Ok(log.into()))));
}

/// The list, with `step` 1 one release, and with 2 the form for it.
fn releases(app: &mut App, step: u8) {
    let project = app.state.projects.values().find(|it| it.name == "crucible").expect("it is there").id;
    app.new_thread(Some(project));
    app.listed = Some(Listed::Releases);
    app.look_at_releases();
    let hours = |it: Time| Some(NOW - it * 60 * MINUTE);
    let release =
        |tag: &str, name: &str, at| Release { tag: tag.into(), name: name.into(), at, ..Release::default() };
    let all = vec![
        Release { draft: true, ..release("v0.5.0", "Sidebar and history", hours(2)) },
        Release { latest: true, ..release("v0.4.0", "Files of any stand", hours(30)) },
        Release { prerelease: true, ..release("v0.4.0-rc.1", "", hours(80)) },
        release("v0.3.2", "Fixes for Windows", hours(400)),
    ];
    app.releases_known(project, Ok(all));
    if step == 0 {
        return;
    }
    app.view_release("v0.4.0".into());
    let body = "## What changed\n\n- Browse the files of any branch or tag\n- Show Markdown as it reads\n\n**Full changes**: v0.3.2...v0.4.0";
    let detail = ReleaseDetail { body: body.into(), author: "anna".into(), ..ReleaseDetail::default() };
    app.release_detail_known(project, "v0.4.0".into(), Ok(detail));
    if step == 2 {
        app.write_release();
    }
}

fn stand(app: &mut App, open: bool) {
    let project = app.state.projects.values().find(|it| it.name == "crucible").expect("it is there").id;
    app.new_thread(Some(project));
    app.listed = Some(Listed::Names);
    app.look_at_names();
    let named = |name: &str, kind| crucible_proto::Named { name: name.into(), kind };
    let names = vec![
        named("main", NameKind::Branch),
        named("fix/logger-flush", NameKind::Branch),
        named("ui/sidebar", NameKind::Branch),
        named("origin/main", NameKind::Remote),
        named("v0.4.0", NameKind::Tag),
        named("v0.3.2", NameKind::Tag),
    ];
    app.names_known(project, Ok(names));
    if !open {
        return;
    }
    app.view_stand("v0.4.0".into());
    let paths = ["README.md", "Cargo.toml", "src/main.rs", "src/log/writer.rs", "docs/start.md"];
    let files = Files { paths: paths.map(str::to_owned).to_vec(), cut: false };
    let commit = format!("{:08x}{}", 0x7c41_e9a2_u64, "0".repeat(32));
    app.stand_known(project, "v0.4.0", Ok((Some(commit.clone()), files)));
    app.open_stand_file("README.md", None, &mut Tx::default());
    let text = "# Crucible\n\nA place to work with **agents** on your projects.\n\n## Start\n\n- Add a project\n- Write what should happen\n- Look at the changes\n";
    let content = Content::Text { text: text.into(), version: commit.clone() };
    app.stand_file_known(project, &commit, "README.md", Ok((Some(content), None)));
    app.stand.files.set_habits(Habits { rendered: true, ..Habits::default() });
}

fn some_pulls(app: &mut App) {
    let project = app.state.projects.values().find(|it| it.name == "crucible").expect("it is there").id;
    app.show_pulls_of(project);
    let like = |number: u64, title: &str, branch: &str| Pull {
        number,
        url: format!("https://github.com/example/crucible/pull/{number}"),
        title: title.into(),
        branch: branch.into(),
        checks: Checks { passed: 5, ..Checks::default() },
        ..pull()
    };
    let hours = |it: Time| NOW - it * 60 * MINUTE;
    let all = vec![
        pull(),
        Pull {
            review: Some(Reviewed::Approved),
            updated: hours(3),
            ..like(41, "Keep what was typed", "keep/typed")
        },
        Pull {
            state: PullState::Draft,
            checks: Checks { pending: 2, ..Checks::default() },
            updated: hours(20),
            ..like(39, "Read the records of Codex", "usage/codex")
        },
        Pull {
            conflicts: true,
            author: "bob".into(),
            updated: hours(90),
            ..like(31, "Fold long answers", "fold")
        },
    ];
    for (project, asked) in app.asked_pulls() {
        app.hear(News::Pulls(project, asked, Ok(PullsFound { pulls: all.clone(), more: false })));
    }
}

fn outgoing(signed: bool) -> Outgoing {
    let commit = |title: &str, credits_agent| Commit { id: title.into(), title: title.into(), credits_agent };
    Outgoing {
        upstream: Some("origin/fix/logger-flush".into()),
        behind: 0,
        branch: Some("fix/logger-flush".into()),
        uncommitted: true,
        commits: vec![
            commit("Test für die letzte Zeile", signed),
            commit("Logger beim Beenden leeren", false),
        ],
        remote: Some("origin".into()),
        onto: Some("main".into()),
        beyond: vec![commit("Logger beim Beenden leeren", false)],
        large: Vec::new(),
        pushed_large: Vec::new(),
        guarded: None,
        github: true,
        fresh: false,
    }
}

/// The changes of a thread with several turns and commits, which are compared to a branch.
fn compared(app: &mut App) {
    filled(app, None);
    let thread = app.open.expect("it is shown");
    app.review.show(Some(Changes { patch: CHANGES.into(), cut: false, ..Changes::default() }));
    app.show_beside(Tab::Changes);
    let commit = |id: &str, title: &str, ago: Time| Logged {
        id: id.into(),
        title: title.into(),
        at: NOW - ago * MINUTE,
        author: "Ada".into(),
        refs: Vec::new(),
        tags: Vec::new(),
        parents: Vec::new(),
    };
    let turns = app.chat.ended_turns();
    let found = Compared {
        head: Some("fix/logger-flush".into()),
        base: Some("main".into()),
        commits: vec![
            commit("4be1f0c29a7d3e5586f1", "Leert den Puffer beim Beenden", 4),
            commit(
                "93cc0de11b2a4f6d7780",
                "Prüft, dass auch die letzte Zeile ankommt, wenn das Programm abbricht",
                130,
            ),
            commit("0a77b21fd4938ce1b65c", "Benennt den Schreiber um", 1500),
        ],
        more: false,
        turns: turns.iter().rev().take(6).map(|it| it.0).collect(),
    };
    app.compared_known(thread, Ok(Some(found)));
    if let Some(Some(it)) = app.in_front().and_then(|it| app.repositories.get_mut(&it)) {
        it.home = Some("github.com/ada/crucible".into());
        it.branches =
            ["main", "fix/logger-flush", "next", "origin/main", "origin/release"].map(str::to_owned).into();
        it.servers = vec!["origin".into()];
    }
}

/// The server has commits that are not here, and with `apart` the other way round too.
fn behind(app: &mut App, apart: bool) {
    conversation(app, TurnState::Finished);
    let mut found = Outgoing { uncommitted: false, behind: 3, ..outgoing(false) };
    if !apart {
        found.commits.clear();
    }
    app.leaving = Some(Leaving { found, ..Leaving::default() });
    if apart {
        app.details.git.open();
    }
}

/// The repository is on no server yet, and is put on one.
fn publishing(app: &mut App, then: fn(&mut Publishing)) {
    conversation(app, TurnState::Finished);
    let found = Outgoing {
        branch: Some("main".into()),
        uncommitted: false,
        remote: None,
        upstream: None,
        onto: None,
        ..outgoing(false)
    };
    app.leaving = Some(Leaving { found, publish: Some(Publishing::default()), ..Leaving::default() });
    let host = |kind, name: &str, account: Option<&str>| ForgeHost {
        kind,
        name: name.into(),
        account: account.map(str::to_owned),
    };
    // Only the first is offered until the user wants the others.
    app.state.repos.offered = HostKind::ALL.into_iter().map(|it| (it, true)).collect();
    app.forge_hosts_known(Ok(vec![
        host(HostKind::Github, "github.com", Some("ada")),
        host(HostKind::Gitlab, "gitlab.com", Some("ada")),
        host(HostKind::Azure, "dev.azure.com", None),
    ]));
    app.choose_forge(HostKind::Github);
    if let Some(publishing) = app.leaving.as_mut().and_then(|it| it.publish.as_mut()) {
        then(publishing);
    }
}

/// A commit is written, or its files are chosen.
fn committing(app: &mut App, choosing: bool) {
    conversation(app, TurnState::Finished);
    let file = |path: &str, lines| Touched { path: path.into(), lines };
    let files = vec![
        file("apps/desktop/src/log/a_folder_that_is_deep/with_a_long_name/writer.rs", Some((42, 7))),
        file("assets/log.png", None),
        file("src/log/writer.rs", Some((3, 1))),
        file("tests/log.rs", Some((18, 0))),
    ];
    let without = if choosing { ["assets/log.png".to_owned()].into() } else { Default::default() };
    let commit = Committing { files: Some(files), without, choosing, ..Committing::default() };
    app.leaving = Some(Leaving { found: outgoing(false), commit: Some(commit), ..Leaving::default() });
}

/// A cheap model is ready to write short texts.
fn writes() -> crucible_proto::WritingNow {
    let writer = crucible_proto::Chosen {
        account: "codex".into(),
        model: "gpt-6-luna".into(),
        effort: Some("low".into()),
        extras: Default::default(),
    };
    let writer = Some(writer);
    crucible_proto::WritingNow { forge_writer: writer.clone(), writer, ..Default::default() }
}

/// One file that GitHub refuses and one that it warns about.
pub fn large_files() -> Vec<LargeFile> {
    vec![
        LargeFile { path: "assets/intro.mp4".into(), bytes: 182_000_000 },
        LargeFile { path: "data/sample.sqlite".into(), bytes: 64_000_000 },
    ]
}

/// Everything is on the server.
fn pushed(app: &mut App) {
    conversation(app, TurnState::Finished);
    let found = Outgoing { uncommitted: false, commits: Vec::new(), ..outgoing(false) };
    app.leaving = Some(Leaving { found, ..Leaving::default() });
    app.no_pull = app.open;
}

pub const CHANGES: &str = include_str!("demo.patch");
/// Line 17 of `src/log/writer.rs` in [`CHANGES`].
pub const WRITER_LINE: &str =
    "        let _ = writeln!(self.file, \"{text}\").and_then(|()| self.file.flush());";

/// A comment on line 17 of `src/log/writer.rs`, as it read when the comment was written.
fn comment_on_writer(code: &str) -> Comment {
    Comment {
        path: "src/log/writer.rs".into(),
        from: 17,
        to: 17,
        code: code.into(),
        text: "Bitte den Rückgabewert begründen. Andere Programme im Repository beenden sich noch anders."
            .into(),
        ..Comment::default()
    }
}
const SCREEN: &str = include_str!("demo.screen");
pub(crate) const NOW: Time = 1_800_000_000_000;
const MINUTE: Time = 60_000;

/// A long conversation whose agent says what it brought along.
fn filled(app: &mut App, open: Option<Part>) {
    conversation(app, TurnState::Finished);
    let thread = app.open.expect("a conversation is open");
    let turns: Vec<Turn> = (0..14)
        .map(|at: u64| {
            let used = 46_000 + at * 7_400 + (at % 3) * 4_100;
            let used = if at > 9 { used - 40_000 } else { used };
            let context = Some(Context { used, size: Some(200_000), compacts: None });
            let usage =
                Usage { context, input: 900, cache_read: used, cache_write: 4_000, ..Usage::default() };
            Turn { usage: Some(usage), ..turn(thread, TurnState::Finished) }
        })
        .collect();
    let mut said: Vec<Item> = app.chat.items().to_vec();
    let reading =
        [("crates/store/src/lib.rs", 42_000), ("crates/core/src/decide.rs", 61_000), ("README.md", 6_000)];
    let running = [("cargo test --workspace", 38_000), ("git log --stat", 9_000)];
    let tool = |class, title: &str, length| Tool {
        call: title.into(),
        name: "Tool".into(),
        class,
        title: title.into(),
        input: Default::default(),
        output: "a".repeat(length),
        diff: None,
        state: ToolState::Done,
        parent: None,
        images: Vec::new(),
    };
    let reading = reading.map(|it| tool(ToolClass::Read, it.0, it.1));
    let running = running.map(|it| tool(ToolClass::Command, it.0, it.1));
    let asking = tool(ToolClass::Task, "Aufrufe von exit suchen", 7_000);
    let tools = reading.into_iter().chain(running).chain([asking]).map(ItemKind::Tool);
    let picture = Attachment { name: "Bildschirmfoto.png".into(), path: String::new(), image: true };
    let asked = ItemKind::User { text: "So sieht es danach aus.".into(), attachments: vec![picture] };
    let thought = ItemKind::Thinking { text: "Der Puffer wird nicht geleert. ".repeat(260), done: true };
    for (at, kind) in tools.chain([asked, thought]).enumerate() {
        let turn = turns[at].id;
        said.push(Item { id: ItemId::new(), thread, turn, started: None, ended: None, kind });
    }
    app.chat.show(thread, Conversation { seq: 5, turns, items: said, ..Conversation::default() });
    let share = |kind, tokens, pieces: &[(&str, u64)]| Share {
        kind,
        tokens,
        pieces: pieces.iter().map(|it| Piece { name: it.0.into(), tokens: it.1 }).collect(),
    };
    let skills = [("commit", 1_900), ("release-notes", 1_600), ("review", 1_300), ("docs", 800)];
    let setup = vec![
        share(ShareKind::System, 3_100, &[]),
        share(ShareKind::Tools, 16_400, &[]),
        share(ShareKind::Mcp, 4_200, &[("github: search", 2_400), ("github: issue", 1_800)]),
        share(ShareKind::Agents, 300, &[("reviewer", 300)]),
        share(ShareKind::Rules, 2_700, &[("CLAUDE.md", 1_900), ("docs/AGENTS.md", 800)]),
        share(ShareKind::Skills, 5_600, &skills),
    ];
    bring(app, 30, setup);
    app.toggle_context();
    app.inspected.open = open;
}

/// A turn that changed many files, some of them new.
fn queued(app: &mut App) {
    conversation(app, TurnState::Running);
    let waiting =
        |text: &str| Queued { turn: TurnId::new(), text: text.into(), attachments: Vec::new(), fresh: false };
    if let Some(thread) = app.open.and_then(|it| app.state.threads.get_mut(&it)) {
        thread.queue = vec![
            waiting("Ergänze danach einen Eintrag im Changelog."),
            waiting(
                "Und prüfe, ob andere Programme im Repository dasselbe Problem haben. Falls ja, liste sie nur auf.",
            ),
        ];
    }
}

fn changed_files(app: &mut App) {
    conversation(app, TurnState::Finished);
    let thread = app.open.expect("a conversation is open");
    let turn = app.chat.last_turn().expect("just made").clone();
    let mut items = app.chat.items().to_vec();
    let answer = items.pop().expect("it ends with an answer");
    let edits = [
        ("apps/desktop/src/sidebar.rs", 141, 28, false),
        ("docs/decisions/0005-project-rail.md", 64, 0, true),
        ("docs/plan.md", 12, 5, false),
        ("apps/desktop/src/tests.rs", 4, 1, false),
        ("apps/desktop/src/speed.rs", 1, 1, false),
    ];
    for (path, added, removed, new) in edits {
        let from = if new { "/dev/null".to_owned() } else { format!("a/{path}") };
        let lines = "-old\n".repeat(removed) + &"+new\n".repeat(added);
        let first = u8::from(!new);
        let at = format!("@@ -{first},{removed} +1,{added} @@");
        let tool = Tool {
            call: path.into(),
            name: "Edit".into(),
            class: ToolClass::Edit,
            title: path.into(),
            input: Default::default(),
            output: String::new(),
            diff: Some(format!("--- {from}\n+++ b/{path}\n{at}\n{lines}")),
            state: ToolState::Done,
            parent: None,
            images: Vec::new(),
        };
        let kind = ItemKind::Tool(tool);
        items.push(Item { id: ItemId::new(), thread, turn: turn.id, started: None, ended: None, kind });
    }
    items.push(answer);
    app.chat.show(thread, Conversation { seq: 3, turns: vec![turn], items, ..Conversation::default() });
}

/// What the agent of the last turn says it brought along.
fn bring(app: &mut App, seq: u64, setup: Vec<Share>) {
    let thread = app.open.expect("a conversation is open");
    let mut turn = app.state.turns[&thread].clone();
    if let Some(last) = app.chat.last_turn() {
        turn = last.clone();
    }
    turn.usage = Some(Usage { setup, ..turn.usage.unwrap_or_default() });
    app.hear(News::from(Update::Event { seq, event: Event::Turn(turn) }));
}

/// A list of things to do and two subagents.
fn work(app: &mut App) {
    if let Some(thread) = app.open.and_then(|it| app.state.threads.get_mut(&it)) {
        let task = |id: &str, title: &str, since| Background {
            call: None,
            file: None,
            id: id.into(),
            title: title.into(),
            class: ToolClass::Command,
            since: NOW - since,
        };
        thread.background =
            vec![task("b1", "cargo watch -x test", 12 * MINUTE), task("b2", "npm run dev", 3 * MINUTE)];
        let program = |pid, name: &str, port, since| Listening {
            pid,
            name: name.into(),
            ports: vec![port],
            since: NOW - since,
        };
        app.servers = vec![program(1, "node", 5173, 3 * MINUTE), program(2, "postgres", 5432, 40 * MINUTE)];
    }
    let thread = app.open.expect("a conversation is open");
    let turn = app.state.active_turn(thread).expect("it works").id;
    let mut known = app.state.turns[&thread].clone();
    let context = Some(Context { used: 123_400, size: Some(200_000), compacts: None });
    known.usage = Some(Usage { context, ..Usage::default() });
    app.hear(News::from(Update::Event { seq: 3, event: Event::Turn(known) }));
    let tool = |call: &str, class, title: &str, state| Tool {
        call: call.into(),
        name: "Tool".into(),
        class,
        title: title.into(),
        input: Default::default(),
        output: String::new(),
        diff: None,
        state,
        parent: None,
        images: Vec::new(),
    };
    let plan = "- [x] Ursache finden\n- [x] `main` anpassen\n- [~] Andere Programme im Repository prüfen\n- [ ] Eintrag im Changelog ergänzen";
    let tools = [
        Tool { output: plan.into(), ..tool("plan", ToolClass::Todo, "", ToolState::Done) },
        tool("a", ToolClass::Task, "Aufrufe von exit suchen", ToolState::Done),
        tool("b", ToolClass::Task, "Tests für den Schreiber lesen", ToolState::Running),
        Tool {
            parent: Some("b".into()),
            ..tool("c", ToolClass::Read, "src/log/tests.rs", ToolState::Running)
        },
    ];
    for (seq, tool) in (4..).zip(tools) {
        let done = tool.state == ToolState::Done;
        let item = Item {
            id: ItemId::new(),
            thread,
            turn,
            started: Some(NOW - MINUTE),
            ended: done.then_some(NOW - MINUTE / 4),
            kind: ItemKind::Tool(tool),
        };
        app.hear(News::from(Update::Event { seq, event: Event::Item(item) }));
    }
}

fn approval(app: &mut App) {
    request(
        app,
        RequestKind::Permission {
            tool: "Bash".into(),
            class: ToolClass::Command,
            title: "cargo test --workspace --locked".into(),
            input: serde_json::json!({ "description": "Alle Tests nach der Änderung ausführen" }),
            lasting: true,
            always: None,
        },
    );
}

fn signed_in(host: &str, name: &str, path: Option<&str>) -> crucible_proto::SignedIn {
    let token_from = path.map(|it| crucible_proto::SecretReference { store: "work".into(), path: it.into() });
    crucible_proto::SignedIn { host: host.into(), name: name.into(), token_from }
}

/// What is known of Git and the servers of repositories, before or after somebody signed in.
fn servers(app: &mut App, signed: bool) {
    use crucible_proto::{HostAccount, HostChoice, HostKind, HostSeen, HostSign};
    let seen = |kind, program: &str, version: Option<&str>, sign| HostSeen {
        kind,
        program: program.into(),
        version: version.map(str::to_owned),
        sign,
        accounts: Vec::new(),
    };
    let mut github = seen(HostKind::Github, "gh", Some("gh version 2.102.0 (2026-09-30)"), HostSign::Out);
    if signed {
        let account = |host: &str, name: &str, works, active| HostAccount {
            host: host.into(),
            name: name.into(),
            works,
            active,
            ..HostAccount::default()
        };
        github.accounts = vec![
            account("github.com", "anna-berg", true, true),
            account("github.com", "harbor-bot", true, false),
            account("git.harbor.dev", "anna", true, true),
            account("git.harbor.dev", "old-anna", false, false),
        ];
        github.sign = HostSign::In { account: "anna-berg".into(), host: "github.com".into() };
        let gone = HostChoice { account: Some("nobody".into()), ..HostChoice::default() };
        app.state.repos.hosts.insert("git.harbor.dev".into(), gone);
    }
    let hosts = vec![
        github,
        seen(HostKind::Gitlab, "glab", None, HostSign::Out),
        seen(HostKind::Azure, "az", None, HostSign::Out),
    ];
    app.hear(News::Forges(Ok((Some("git version 2.52.0.windows.1".into()), hosts))));
}

/// With an account of its own for an owner and for a repository, one of which is signed out by now.
fn ruled_servers(app: &mut App) {
    overview(app);
    servers(app, true);
    for project in app.state.projects.values() {
        let kin = app.list.kin.entry(project.id).or_default();
        kin.home = Some(format!("github.com/harbor/{}", project.name));
    }
    let choice = app.state.repos.hosts.entry("github.com".into()).or_default();
    choice.owners.insert("harbor".into(), "harbor-bot".into());
    choice.repositories.insert("harbor/website".into(), "left".into());
    app.forges.open.insert("github".into());
    app.page = Some(Page::SourceControl);
}

fn overview(app: &mut App) {
    app.clock = || NOW;
    app.now = NOW;
    app.here = "workbench".into();
    app.user = Some("anna".into());
    app.connection = Connection::Connected;
    let project = |name: &str| Project {
        id: ProjectId::new(),
        name: name.into(),
        root: format!("/work/{name}"),
        trusted: true,
        icon: None,
        pinned: false,
        archived: false,
        own_actions: false,
        setup: None,
        folder: None,
        keep_builds: name == "website",
        tracked: Vec::new(),
        actions: vec![
            ProjectAction {
                name: "Test".into(),
                command: "cargo test".into(),
                sign: ActionSign::Test,
                on_worktree: true,
                ..ProjectAction::default()
            },
            ProjectAction {
                name: "Start".into(),
                command: "cargo run".into(),
                keys: "mod+shift+s".into(),
                page: "localhost:5173".into(),
                opens_page: true,
                ends: true,
                ..ProjectAction::default()
            },
        ],
    };
    let projects = vec![project("crucible"), project("website")];
    let own = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.crucible/icon.svg");
    app.emblems.show(&projects[0].root, Some(own.into()));
    let thread = |project: &Project, title: &str, branch: &str, minutes: Time| Thread {
        workdir: project.root.clone(),
        branch: Some(branch.to_owned()).filter(|it| !it.is_empty()),
        updated: NOW - minutes * MINUTE,
        ..thread(project.id, title)
    };
    let (crucible, website) = (&projects[0], &projects[1]);
    let threads = vec![
        Thread { pinned: true, ..thread(crucible, "Check the logger's buffering", "fix/logger-flush", 4) },
        Thread { unread: true, ..thread(crucible, "Sidebar cannot be moved", "ui/sidebar", 38) },
        thread(crucible, "Update dependencies", "", 190),
        thread(website, "Adapt the home page for phones", "mobile", 3),
        thread(website, "Contact form", "", 2_900),
        Thread {
            snoozed_until: Some(NOW + 600 * MINUTE),
            ..thread(website, "Serve our own fonts", "", 1_500)
        },
        Thread { state: ThreadState::Settled, ..thread(crucible, "License check in CI", "", 4_400) },
    ];
    let turns = vec![
        Turn { started: NOW - 3 * MINUTE, ..turn(threads[3].id, TurnState::Running) },
        turn(threads[4].id, TurnState::Failed),
    ];
    app.project = Some(projects[0].id);
    app.repositories.insert(
        projects[0].id,
        Some(Repository {
            branch: Some("main".into()),
            branches: ["main", "fix/logger-flush", "ui/sidebar", "origin/main", "origin/next"]
                .map(str::to_owned)
                .to_vec(),
            servers: vec!["origin".into()],
            usual: Some("main".into()),
            home: Some("github.com/example/crucible".into()),
            within: Some(String::new()),
            address: None,
        }),
    );
    app.hear(News::from(Update::Snapshot {
        seq: 0,
        overview: Overview { projects, threads, turns, ..Overview::default() },
    }));
    let account = |id: &str, name: &str, modes: &[Mode], efforts: &[&str], models: &[&str]| Account {
        id: id.into(),
        name: name.into(),
        version: None,
        provider: id.into(),
        own: false,
        signs_in: id != "opencode",
        only: false,
        missing: false,
        unchecked: None,
        who: None,
        signed_out: false,
        plan: None,
        email: None,
        endpoint: None,
        signs_out: false,
        setup: None,
        same_as: None,
        problem: None,
        capabilities: Capabilities {
            steer: true,
            reads: true,
            fork: true,
            resume: true,
            modes: modes.to_vec(),
            efforts: efforts.iter().map(|it| it.to_string()).collect(),
            writes: true,
            studies: id != "opencode",
            lists: false,
            forgets: false,
        },
        models: models.iter().map(|it| Model::new(it.to_lowercase(), *it)).collect(),
        limits: Vec::new(),
        limits_at: None,
        resets: None,
    };
    let all = [Mode::ReadOnly, Mode::Supervised, Mode::AcceptEdits, Mode::Automatic, Mode::Full];
    let efforts = ["low", "medium", "high", "xhigh", "max"];
    app.accounts = vec![
        account("claude", "Claude Code", &all, &efforts, &["Opus 5.5", "Sonnet 5.5", "Haiku 5.5"]),
        account("codex", "Codex", &all, &efforts[..4], &["GPT-6.3 Astra", "GPT-6.2 Sol"]),
        account("opencode", "OpenCode", &[Mode::ReadOnly, Mode::Supervised], &[], &["Big Pickle"]),
    ];
}

/// The first start on a computer with two agents, as in the reference pictures.
fn welcome(app: &mut App) {
    overview(app);
    let accounts = std::mem::take(&mut app.accounts);
    *app = App::new();
    (app.clock, app.now) = (|| NOW, NOW);
    app.connection = Connection::Connected;
    app.here = "workbench".into();
    app.accounts = accounts;
    let others = [
        ("antigravity", "Antigravity"),
        ("fx", "fx"),
        ("grok", "Grok Build"),
        ("kiro", "Kiro"),
        ("muse", "Muse Code"),
        ("pi", "Pi"),
    ];
    let others = others.map(|(id, name)| Account {
        id: id.into(),
        name: name.into(),
        provider: id.into(),
        ..app.accounts[2].clone()
    });
    app.accounts.extend(others);
    app.accounts[2..].iter_mut().for_each(|it| it.missing = true);
    app.start.wanted = true;
}

fn more_accounts(app: &mut App) {
    let first = app.accounts[1].clone();
    let problem = Some("Codex is not signed in".into());
    app.accounts[0].version = Some("3.0.14".into());
    app.accounts[0].unchecked = Some(Unchecked { checked: "2.1.330".into(), newer: true });
    app.accounts
        .insert(2, Account { id: "codex-1".into(), name: "Arbeit".into(), own: true, problem, ..first });
}

/// Where the projects are, the same on every computer that draws this.
const PROJECTS: &str = "/Projekte";

/// The palette where it asks for the place of a copy.
fn copying(app: &mut App, address: &str, folders: [&str; 3]) {
    app.state.defaults.folder = PROJECTS.into();
    app.open_palette(Some(View::Address(None)), &mut Tx::default());
    if let Some(palette) = &mut app.palette {
        palette.search = TextEdit::new(address);
    }
    app.submit_palette(&mut Tx::default());
    listed(app, folders);
}

/// What is in the folder of the projects.
fn listed(app: &mut App, folders: [&str; 3]) {
    let folders = folders.map(Into::into).into();
    let folder = Folder { path: PROJECTS.into(), above: Some("/".into()), folders };
    app.hear(News::Folder(None, format!("{PROJECTS}{}", std::path::MAIN_SEPARATOR), Ok(folder)));
}

/// The palette with these words in it.
fn looking_for(app: &mut App, words: &str) {
    app.toggle_palette(&mut Tx::default());
    if let Some(palette) = &mut app.palette {
        palette.search = TextEdit::new(words);
    }
}

fn thread(project: ProjectId, title: &str) -> Thread {
    Thread {
        id: ThreadId::new(),
        project: Some(project),
        title: title.into(),
        account: "claude".into(),
        model: None,
        effort: None,
        extras: Default::default(),
        mode: Mode::Supervised,
        workdir: String::new(),
        branch: None,
        base: None,
        origin: None,
        state: ThreadState::Active,
        pinned: false,
        links: Vec::new(),
        watching: None,
        snoozed_until: None,
        resumes: None,
        stays: false,
        revived: None,
        settled: None,
        restored: false,
        moved: false,
        work_on: None,
        onward: None,
        was_away: false,
        lost: false,
        dropped: Vec::new(),
        kept: Vec::new(),
        background: Vec::new(),
        goal: None,
        unread: false,
        queue: Vec::new(),
        from: None,
        rewound: None,
        side: None,
        ahead: false,
        gone: None,
        forked: None,
        merged: Vec::new(),
        came: None,
        ran_on: None,
        brought: None,
        remote: None,
        native: None,
        generation: 1,
        created: 0,
        updated: NOW,
    }
}

fn turn(thread: ThreadId, state: TurnState) -> Turn {
    Turn {
        id: TurnId::new(),
        thread,
        state,
        started: NOW - MINUTE,
        ended: (state == TurnState::Finished).then_some(NOW - MINUTE + 48_000),
        usage: None,
        error: None,
        on_its_own: false,
        shared: false,
        at: None,
        compacts: false,
        fresh: false,
        using: None,
    }
}

/// The window tells of other threads, of the last one last.
fn toasts(app: &mut App, whys: &[Why]) {
    conversation(app, TurnState::Finished);
    app.settings.notices.inside = true;
    let mut others: Vec<_> =
        app.state.threads.values().filter(|it| Some(it.id) != app.open).cloned().collect();
    others.sort_by(|a, b| a.title.cmp(&b.title));
    for (why, thread) in whys.iter().zip(others) {
        app.show_toast(Told { thread: thread.id, title: thread.title, why: *why });
    }
}

fn terminal(app: &mut App, ended: bool) {
    conversation(app, TurnState::Finished);
    app.review.show(Some(Changes { patch: CHANGES.into(), cut: false, ..Changes::default() }));
    let place = TerminalPlace::Thread { thread: app.open.expect("just opened") };
    let one = |title: &str, ended: bool| Terminal {
        id: TerminalId::new(),
        place: if title.is_empty() { app.project_place().unwrap_or(place) } else { place },
        title: title.into(),
        ended,
        code: ended.then_some(127),
    };
    app.terminals_of(None, vec![one("cargo test", ended), one("", false)]);
    app.type_in(app.terminals[0].id, &mut Tx::default());
    write(app, app.terminals[0].id, &on_screen());
}

/// The same in tabs beside the chat.
fn terminal_tabs(app: &mut App) {
    terminal(app, false);
    let alone = |it: &Terminal| Group { ids: vec![it.id], active: it.id, stacked: false };
    let tabs = app.terminals.iter().map(alone).collect();
    app.racks = vec![Rack::of_groups(app.terminals[0].place, Vec::new(), tabs)];
    let last = app.terminals[1].id;
    app.type_in(last, &mut Tx::default());
    write(app, last, &on_screen());
}

/// A desktop in two colours with a window in it.
fn still_desktop(width: u32, height: u32) -> rune::Pixels {
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let window = (120..520).contains(&x) && (80..320).contains(&y);
            let pixel = if window && y < 104 {
                [60, 64, 72, 255]
            } else if window {
                [236, 238, 241, 255]
            } else {
                [(30 + y / 8) as u8, (70 + x / 16) as u8, 120, 255]
            };
            rgba.extend_from_slice(&pixel);
        }
    }
    rune::Pixels::from_rgba(width, height, rgba)
}

fn on_screen() -> String {
    SCREEN.replace("\\e", "\x1b").replace('\n', "\r\n").trim_end().to_owned()
}

/// As if the program had written this.
fn write(app: &App, terminal: TerminalId, output: &str) {
    let pane = app.seen.pane(terminal).expect("it is seen");
    let output = output.as_bytes().to_vec();
    pane.sink(|| {})(TerminalData::Start { columns: 64, rows: 36, output });
}

const WRITER: &str = r#"//! Writes the log in blocks, so that a line does not cost a call to the system.

use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

/// How much is collected before it is written.
const BLOCK: usize = 8 * 1024;

pub struct Writer {
    file: File,
    buffer: Vec<u8>,
}

impl Writer {
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let file = File::options().create(true).append(true).open(path)?;
        Ok(Self { file, buffer: Vec::with_capacity(BLOCK) })
    }

    pub fn line(&mut self, text: &str) -> io::Result<()> {
        self.buffer.extend_from_slice(text.as_bytes());
        self.buffer.push(b'\n');
        if self.buffer.len() >= BLOCK { self.flush() } else { Ok(()) }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.write_all(&self.buffer)?;
        self.buffer.clear();
        Ok(())
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}
"#;

/// This file is open, with this in it.
fn written(app: &mut App, path: &str, text: &str) {
    files(app, None);
    app.open_file(path, None, &mut Tx::default());
    let content = Content::Text { text: text.into(), version: "1".into() };
    app.hear(News::File(app.open.expect("just opened"), path.into(), 0, Ok(content)));
}

/// What the file of a project offers.
fn offer_actions(app: &mut App, project: ProjectId) {
    let one = |name: &str, command: &str, sign| ProjectAction {
        name: name.into(),
        command: command.into(),
        sign,
        ..ProjectAction::default()
    };
    let start = ProjectAction { on_worktree: true, ..one("Install", "pnpm install", ActionSign::Configure) };
    let all = vec![
        one("Preview", "pnpm build && pnpm preview --port 4173", ActionSign::Play),
        one("Check types", "pnpm tsc --noEmit", ActionSign::Lint),
        start,
    ];
    app.hear(News::Declared(project, Some(all)));
}

fn files(app: &mut App, shown: Option<&str>) {
    conversation(app, TurnState::Finished);
    app.review.show(Some(Changes { patch: CHANGES.into(), cut: false, ..Changes::default() }));
    let paths = [
        ".github/workflows/ci.yml",
        "docs/aufbau.md",
        "src/log/mod.rs",
        "src/log/rotate.rs",
        "src/log/writer.rs",
        "src/main.rs",
        "src/net/client.rs",
        "tests/log.rs",
        ".gitignore",
        "Cargo.lock",
        "Cargo.toml",
        "README.md",
    ];
    app.files.list(Files { paths: paths.map(str::to_owned).to_vec(), cut: false });
    app.show_beside(Tab::Files);
    app.open_file(shown.unwrap_or("src/main.rs"), shown.map(|_| 20), &mut Tx::default());
    let content = Content::Text { text: WRITER.into(), version: "1".into() };
    match shown {
        Some(path) => app.hear(News::File(app.open.expect("just opened"), path.into(), 0, Ok(content))),
        None => app.files.close(),
    }
}

/// A long conversation that the provider has forgotten, after one that was summed up before that.
fn compact(app: &mut App, state: TurnState) {
    conversation(app, TurnState::Finished);
    let thread = app.open.expect("a conversation is open");
    let summary = Turn { on_its_own: true, compacts: true, ..turn(thread, state) };
    let error = (state == TurnState::Failed).then(|| "Not enough messages to compact.".to_owned());
    let summary = Turn { error, ..summary };
    let first = if state == TurnState::Finished { COMPACTS_IDLE } else { COMPACTS_FIRST };
    let said = [first, COMPACTED].map(|text| Item {
        id: ItemId::new(),
        thread,
        turn: summary.id,
        started: None,
        ended: None,
        kind: ItemKind::Notice { text: text.into() },
    });
    let mut last = turn(thread, TurnState::Finished);
    let context = Some(Context { used: 412_300, size: Some(1_000_000), compacts: None });
    last.usage = Some(Usage { context, kept: Some(NOW - MINUTE), ..Usage::default() });
    let asked = ItemKind::User { text: "Prüfe noch die Tests.".into(), attachments: Vec::new() };
    let answer = ItemKind::Text { text: "Alle Tests laufen durch.".into() };
    let after = [asked, answer].map(|kind| Item {
        id: ItemId::new(),
        thread,
        turn: last.id,
        started: None,
        ended: None,
        kind,
    });
    let mut turns = app.chat.turns().to_vec();
    let mut items = app.chat.items().to_vec();
    turns.push(summary.clone());
    items.extend(said);
    let mut newest = summary;
    if state == TurnState::Finished {
        newest = last.clone();
        turns.push(last);
        items.extend(after);
    }
    app.chat.show(thread, Conversation { seq: 3, turns, items, ..Conversation::default() });
    app.hear(News::from(Update::Event { seq: 4, event: Event::Turn(newest) }));
    *app.draft_mut() = TextEdit::new("Und jetzt räum auf.");
}

fn conversation(app: &mut App, state: TurnState) {
    overview(app);
    // What is in the files is what matters here.
    app.review.fold_new(false);
    let id =
        app.state.threads.values().find(|it| it.title.starts_with("Check the logger")).expect("just made").id;
    let turn = turn(id, state);
    let item = |kind| Item { id: ItemId::new(), thread: id, turn: turn.id, started: None, ended: None, kind };
    let tool = |class, title: &str, output: &str| Tool {
        call: title.into(),
        name: "Tool".into(),
        class,
        title: title.into(),
        input: Default::default(),
        output: output.into(),
        diff: None,
        state: ToolState::Done,
        parent: None,
        images: Vec::new(),
    };
    let mut items = vec![
        item(ItemKind::User { text: "The logger loses the last lines when it exits. Find out why and fix it.".into(), attachments: Vec::new() }),
        item(ItemKind::Thinking { text: "**Looking for the buffer**\n\nThe logger writes into a buffer. Is it flushed on exit?".into(), done: true }),
        item(ItemKind::Tool(tool(ToolClass::Read, "src/log/writer.rs", ""))),
        item(ItemKind::Tool(tool(ToolClass::Read, "src/main.rs", ""))),
        item(ItemKind::Tool(tool(ToolClass::Search, "flush", ""))),
        item(ItemKind::Text { text: "The writer buffers 8 KiB and flushes only when the buffer is full. `main` relies on `Drop`, but `std::process::exit` runs no destructors:\n\n```rust\nfn main() {\n    let log = Writer::open(\"app.log\");\n    // Exits at once, without `Drop`\n    std::process::exit(run(&log));\n}\n```\n\nI return the code from `main` instead of ending the process the hard way.".into() }),
        item(ItemKind::Tool(Tool {
            diff: Some("--- a/src/main.rs\n+++ b/src/main.rs\n@@ -1,7 +1,8 @@\n use crate::log::Writer;\n+use std::process::ExitCode;\n \n-fn main() {\n+fn main() -> ExitCode {\n     let log = Writer::open(\"app.log\");\n-    std::process::exit(run(&log));\n+    ExitCode::from(run(&log))\n }\n".into()),
            ..tool(ToolClass::Edit, "src/main.rs", "")
        })),
        item(ItemKind::Tool(tool(ToolClass::Command, "cargo test log", "test log::keeps_last_lines ... ok"))),
        item(ItemKind::Tool(Tool { state: ToolState::Failed, ..tool(ToolClass::Command, "cargo clippy", "error: unused import: `std::io::Write`\n --> src/log/writer.rs:3:5") })),
    ];
    for (item, seconds) in [(1, 8), (7, 42), (8, 75)] {
        items[item].started = Some(NOW - MINUTE);
        items[item].ended = Some(NOW - MINUTE + seconds * 1000);
    }
    if state == TurnState::Finished {
        items.push(item(ItemKind::Text { text: "Fixed. The logger now writes the last lines too:\n\n- `main` returns an `ExitCode`, so `Drop` runs and flushes the buffer.\n- A test checks that the last line is in the file.".into() }));
    }
    app.open(id);
    app.hear(News::Conversation(
        id,
        Conversation { seq: 1, turns: vec![turn.clone()], items, ..Conversation::default() },
    ));
    app.hear(News::from(Update::Event { seq: 2, event: Event::Turn(turn) }));
    *app.draft_mut() = TextEdit::new("");
}

/// The project says how new worktrees are made ready, which the user has not agreed to yet.
fn setup(app: &mut App, changed: bool) {
    overview(app);
    app.apart = true;
    let Some(project) = app.project() else { return };
    let new = WorktreeSetup {
        setup: "cargo fetch --locked".into(),
        copy: vec![".env".into(), "apps/web/.env.local".into()],
        cleanup: "docker compose down".into(),
    };
    if let Some(project) = app.state.projects.get_mut(&project).filter(|_| changed) {
        let old = WorktreeSetup { setup: "cargo fetch".into(), copy: vec![".env".into()], ..new.clone() };
        project.setup = Some(old);
    }
    app.setup_known(project, Known { setup: Some(new), found: None });
}

fn request(app: &mut App, kind: RequestKind) {
    let (thread, turn) = (app.open.expect("a conversation is open"), TurnId::new());
    let request = Request { id: RequestId::new(), thread, turn, generation: 1, native: "1".into(), kind };
    app.hear(News::from(Update::Event { seq: 3, event: Event::RequestOpened(request) }));
}

/// A made-up image, in a file like a real one.
fn picture(name: &str, (width, height): (u32, u32)) -> Attachment {
    let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    let shade = |(x, y): (u32, u32)| {
        let bar = y < 60 || (x < 220 && y % 70 < 26);
        if bar {
            [94, 110, 160, 255]
        } else {
            [(40 + x * 90 / width) as u8, (44 + y * 60 / height) as u8, 88, 255]
        }
    };
    let pixels: Vec<u8> = pixels.flat_map(shade).collect();
    let image = ClipboardImage::from_rgba(width, height, &pixels).expect("as many pixels as its size says");
    let path = previews::kept(&format!("{width}x{height}.png"), image.png());
    Attachment { name: name.into(), image: true, ..plain(&path) }
}

/// A tab nobody went anywhere with yet.
fn blank(app: &mut App) {
    browsing(app, 600);
    app.servers.clear();
    app.browser.live.lock().expect("nobody else holds it").page.url = "about:blank".into();
    app.browser.address = TextEdit::new("");
}

/// The browser beside the chat with a small web app `width` points wide: a bar, a heading, two lines and a button.
fn browsing(app: &mut App, width: u32) {
    conversation(app, TurnState::Finished);
    app.show_beside(Tab::Browser);
    // A small web app: a bar, a heading, two lines and a button.
    let height = 760u32;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let pixel = match (x, y) {
                (_, 0..56) => [24, 28, 36, 255],
                (40..360, 96..128) => [40, 44, 52, 255],
                (40.., 152..164) if x + 40 < width => [196, 200, 208, 255],
                (40.., 180..192) if x + 160 < width => [196, 200, 208, 255],
                (40..200, 224..268) => [37, 99, 235, 255],
                _ => [255, 255, 255, 255],
            };
            rgba.extend_from_slice(&pixel);
        }
    }
    let pixels = rune::Pixels::from_rgba(width, height, rgba);
    let project = app.thread().and_then(|it| it.project);
    let tab = |id: &str, url: &str, title: &str| crucible_proto::BrowserTab {
        id: id.into(),
        url: url.into(),
        title: title.into(),
        opener: None,
    };
    let tabs = vec![
        tab("1", "http://localhost:5173/", "Writer"),
        tab("2", "http://localhost:5173/settings", "Settings"),
    ];
    let page = crucible_proto::BrowserPage {
        url: "http://localhost:5173/settings".into(),
        title: "Settings".into(),
        back: true,
        ..Default::default()
    };
    app.browser = crate::browser::Browsing::still((None, (project, None, None)), tabs, page, pixels);
    // A blue square with a light bar in it.
    let bar = |at: usize| (10..22).contains(&(at / 32)) && (6..26).contains(&(at % 32));
    let icon = (0..32 * 32).flat_map(|at| if bar(at) { [219, 234, 254, 255] } else { [37, 99, 235, 255] });
    let icon = rune::Pixels::from_rgba(32, 32, icon.collect());
    app.browser.icons.insert((None, "http://localhost:5173".into()), icon);
    app.look_into_browser();
}
