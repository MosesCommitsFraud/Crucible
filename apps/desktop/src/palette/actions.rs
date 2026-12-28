//! Everything the window can do right now.

use crucible_kit::Texts;
use crucible_theme::icons;

use super::View;
use super::items::Item;
use super::{places, ports, thread};
use crate::actions::view::glyph;
use crate::app::App;
use crate::overview::{self, Grouping, Only, Shelf};
use crate::picker::efforts_of;
use crate::project::Listed;
use crate::settings::Page;
use crate::shortcuts::Shortcut;
use crate::tabs::Tab;
use crate::usage::Cause;

/// In the order of the reference, and after that what only Crucible has.
pub fn actions(app: &App, texts: &'static Texts) -> Vec<Item> {
    let mut items = starting(app, texts);
    if let Some(open) = app.thread() {
        items.extend(thread::share(app, open, texts));
        items.push(thread::restart(app, open, texts));
        items.extend(beside(app, texts));
        items.extend(thread::talk(app, open, texts));
        items.extend(thread::links(app, texts));
        items.extend(thread::items(app, open, texts));
        let find = Item::act("find-contents", &icons::TEXT_SEARCH, texts.find_in_project, |app, _, tx| {
            app.find_contents(tx);
        });
        items.push(go_to_file(texts));
        items.push(find.keys(Shortcut::FindContents).also(&[texts.find_contents]));
    }
    items.extend(adding(app, texts));
    items.extend(looks(texts));
    items.push(grouping(app, texts));
    items.extend(pages(app, texts));
    items.extend(ports::command(app, texts));
    items.extend(places::settings_of_project(app, texts));
    items.extend(answering(app, texts));
    items.extend(lists(app, texts));
    items.extend(panels(app, texts));
    items.extend(areas(texts));
    items.extend(going(app, texts));
    items.extend(own(app));
    items
}

fn starting(app: &App, texts: &Texts) -> Vec<Item> {
    let here = app.project().and_then(|it| app.state.projects.get(&it));
    let new = match here {
        Some(project) => {
            let id = project.id;
            let new = Item::act("new", &icons::SQUARE_PEN, "", move |app, _, tx| {
                app.new_thread(Some(id));
                app.write(tx);
            });
            new.naming(texts.new_thread_in, &app.title_of(project)).also(&[texts.new_thread])
        }
        None => Item::act("new", &icons::SQUARE_PEN, texts.new_thread, |app, _, tx| {
            app.new_thread(None);
            app.write(tx);
        }),
    };
    let free = Item::act("new-free", &icons::MESSAGE_SQUARE_DASHED, texts.new_thread_free, |app, _, tx| {
        app.new_free_thread(tx);
    });
    let which = Item::opens("new-in", &icons::SQUARE_PEN, texts.new_thread_where, View::Where);
    let which = (!app.state.projects.is_empty()).then_some(which);
    [new.keys(Shortcut::NewHere)].into_iter().chain(which).chain([free.keys(Shortcut::NewFree)]).collect()
}

/// What there is of the project and the thread beside the chat.
fn beside(app: &App, texts: &Texts) -> [Item; 3] {
    let list = |key: &str, glyph, name, tab| {
        Item::act(key, glyph, name, move |app, _, _| app.show_beside(tab)).also(&[texts.workspace_panel])
    };
    [
        list("pulls-beside", &icons::GIT_PULL_REQUEST, texts.show_pulls_beside, Tab::Pulls),
        list("issues-beside", &icons::CIRCLE_DOT, texts.show_issues_beside, Tab::Issues),
        list("subagents", &icons::AGENT, texts.show_agents, Tab::Subagents)
            .also(&["agents", "delegated"])
            .off(!app.has_subagents()),
    ]
}

fn go_to_file(texts: &Texts) -> Item {
    let item =
        Item::act("go-to-file", &icons::FILE_SEARCH, texts.go_to_file, |app, _, tx| app.go_to_file(tx));
    item.keys(Shortcut::GoToFile).also(&[texts.files_program])
}

fn adding(app: &App, texts: &Texts) -> [Item; 3] {
    let from = app.where_to_add();
    [
        Item::opens("create-project", &icons::FOLDER_GIT_2, texts.create_project, View::Name),
        Item::opens("add-project", &icons::FOLDER_PLUS, texts.add_project, from),
        Item::opens("clone-project", &icons::LINK, texts.clone_project, View::Address(None)),
    ]
}

fn looks(texts: &Texts) -> [Item; 3] {
    [
        Item::opens("themes", &icons::PALETTE, texts.change_theme, View::Themes)
            .keys(Shortcut::Theme)
            .also(&[texts.themes, texts.appearance]),
        Item::opens("brightness", &icons::MONITOR, texts.change_brightness, View::Brightness)
            .keys(Shortcut::Brightness)
            .also(&[texts.light, texts.dark, texts.like_system]),
        Item::act("theme-editor", &icons::PALETTE, texts.toggle_theme_editor, |app, _, _| {
            app.toggle_theme_editor();
        })
        .keys(Shortcut::ThemeEditor),
    ]
}

fn grouping(app: &App, texts: &Texts) -> Item {
    let (name, other) = match app.list.grouping {
        Grouping::Project => (texts.boring_off, Grouping::State),
        Grouping::State => (texts.boring_on, Grouping::Project),
    };
    let item = Item::act("group", &icons::FOLDER, name, move |app, _, _| {
        (app.sidebar, app.list.grouping) = (true, other);
    });
    item.also(&[texts.boring_sidebar, texts.group_by_project])
}

fn pages(app: &App, texts: &Texts) -> Vec<Item> {
    let page =
        |key: &str, glyph, name, page| Item::act(key, glyph, name, move |app, _, _| app.show_page(page));
    let mut items = vec![Item::act("pulls", &icons::GIT_PULL_REQUEST, texts.open_pulls, |app, _, tx| {
        app.go_to_pulls(tx);
    })];
    if !app.state.projects.is_empty() {
        let graph = Item::act("pull-graph", &icons::GIT_MERGE, texts.open_pull_graph, |app, _, _| {
            app.show_pulls();
            app.show_pull_graph(true);
        });
        items.push(graph.also(&[texts.live, texts.history]));
    }
    items.push(Item::act("issues", &icons::CIRCLE_DOT, texts.open_issues, |app, _, tx| app.go_to_issues(tx)));
    if !app.issue_targets().is_empty() {
        items.push(Item::act("new-issue", &icons::CIRCLE_DOT, texts.issue_new, |app, _, tx| {
            app.show_issues();
            app.write_issue(tx);
        }));
    }
    items.push(Item::act("reviews", &icons::FILE_DIFF, texts.open_reviews, |app, _, _| app.show_reviews()));
    if !overview::threads(app, Shelf::Snoozed).is_empty() {
        let snoozed = Item::act("snoozed", &icons::CLOCK, texts.show_snoozed, |app, _, tx| {
            app.show_snoozed(tx);
        });
        items.push(snoozed);
    }
    items.push(Item::act("settled", &icons::HISTORY, texts.open_settled, |app, _, _| app.show_settled()));
    if app.in_front().is_some() {
        items.push(list("runs", &icons::WORKFLOW, texts.open_runs, Listed::Runs));
    }
    items.push(page("usage", &icons::USAGE, texts.open_usage, Page::Usage).keys(Shortcut::Usage));
    let settings =
        Item::act("settings", &icons::SETTINGS, texts.open_settings, |app, _, _| app.toggle_settings());
    items.push(settings.keys(Shortcut::Settings));
    items
}

/// What answers next.
fn answering(app: &App, texts: &Texts) -> Vec<Item> {
    let mut items = Vec::new();
    if app.account().is_some_and(|it| !it.models.is_empty()) {
        let model = Item::act("model", &icons::AGENT, texts.change_model, |app, _, tx| app.pick(tx));
        items.push(model.keys(Shortcut::Model));
    }
    if !efforts_of(app).is_empty() {
        let effort =
            Item::act("effort", &icons::BRAIN, texts.change_effort, |app, _, tx| app.pick_effort(tx));
        items.push(effort.keys(Shortcut::Effort));
    }
    items
}

fn list(key: &str, glyph: &'static rune::Icon, name: &str, listed: Listed) -> Item {
    Item::act(key, glyph, name, move |app, _, _| {
        app.new_thread(app.in_front());
        app.list_on_page(listed);
    })
}

/// What else there is of the project, and what waits elsewhere.
fn lists(app: &App, texts: &Texts) -> Vec<Item> {
    let mut items = Vec::new();
    if app.in_front().is_some() {
        items.extend([
            list("history", &icons::GIT_COMMIT_HORIZONTAL, texts.history, Listed::History),
            list("names", &icons::TAG, texts.names, Listed::Names),
            list("releases", &icons::PACKAGE, texts.releases, Listed::Releases),
            list("scripts", &icons::PLAY, texts.project_actions, Listed::Actions),
        ]);
    }
    if app.can_sync() {
        // Nobody else may have the branch yet.
        let alone = app.sync.tracking.as_ref().is_some_and(|it| it.upstream.is_none());
        let name = if alone { texts.sync_publish } else { texts.sync };
        items.push(Item::act("sync", &icons::REFRESH_CW, name, |app, _, _| app.sync_project()));
    }
    let by = |key: &str, name, cause: Cause| {
        Item::act(key, &icons::USAGE, name, move |app, _, tx| {
            app.spending.cause = cause;
            app.show_page(Page::Usage);
            tx.scroll_into_view("breakdown");
        })
    };
    items.extend([
        Item::act("inbox", &icons::INBOX, texts.inbox, |app, _, _| app.toggle_inbox()),
        by("usage-by-effort", texts.usage_by_effort, Cause::Effort),
        by("usage-by-project", texts.usage_by_project, Cause::Project),
        by("usage-by-thread", texts.usage_by_thread, Cause::Thread),
        Item::act("environments", &icons::SERVER, texts.environments, |app, _, _| {
            app.show_page(Page::Environments);
        }),
        Item::act("machines", &icons::HARD_DRIVE, texts.machines, |app, _, _| {
            app.show_page(Page::Machines);
        }),
        Item::act("access", &icons::SHIELD_CHECK, texts.remote_access, |app, _, _| {
            app.show_page(Page::Access);
        }),
        Item::act("local-models", &icons::CHIP, texts.local_models, |app, _, _| app.show_page(Page::Local)),
    ]);
    items
}

fn panels(app: &App, texts: &Texts) -> Vec<Item> {
    let mut items = vec![
        Item::act("sidebar", &icons::PANEL_LEFT, texts.toggle_sidebar, |app, _, _| app.toggle_sidebar())
            .keys(Shortcut::Sidebar),
    ];
    if app.open.is_some() {
        items.extend([
            Item::act("changes", &icons::PANEL_RIGHT, texts.toggle_changes, |app, _, _| {
                app.toggle_tab(Tab::Changes)
            })
            .keys(Shortcut::Changes),
            Item::act("files", &icons::FOLDER, texts.toggle_files, |app, _, _| app.toggle_tab(Tab::Files))
                .keys(Shortcut::Files),
            Item::act("terminal", &icons::SQUARE_TERMINAL, texts.toggle_terminal, |app, _, tx| {
                app.toggle_terminal(tx);
            })
            .keys(Shortcut::Terminal),
        ]);
        if app.beside() && app.panel.shown.is_browser() && app.browser.has_page() {
            items.push(Item::act(
                "find-in-page",
                &icons::TEXT_SEARCH,
                texts.find_in_browser,
                |app, _, tx| {
                    app.find_in_page(tx);
                },
            ));
        }
    }
    items
}

/// The same as F6.
fn areas(texts: &Texts) -> [Item; 2] {
    [
        Item::act("next-area", &icons::MONITOR, texts.focus_next_area, |app, _, tx| app.step_area(true, tx))
            .keys(Shortcut::NextArea),
        Item::act("previous-area", &icons::MONITOR, texts.focus_previous_area, |app, _, tx| {
            app.step_area(false, tx);
        })
        .keys(Shortcut::PreviousArea),
    ]
}

/// Where one was, and what the list shows.
fn going(app: &App, texts: &Texts) -> Vec<Item> {
    let mut items = Vec::new();
    if app.can_go_to_last() {
        items.push(
            Item::act("back", &icons::ARROW_LEFT, texts.go_back, |app, _, _| app.go_to_last())
                .keys(Shortcut::Back),
        );
    }
    if app.can_go_to_next() {
        items.push(
            Item::act("forward", &icons::ARROW_RIGHT, texts.go_forward, |app, _, _| app.go_to_next())
                .keys(Shortcut::Forward),
        );
    }
    if app.project().is_some_and(|it| !app.read_of(it).is_empty()) {
        items.push(Item::act("settle-read", &icons::CHECK_CHECK, texts.settle_read, |app, _, _| {
            if let Some(project) = app.project() {
                app.settle_all(app.read_of(project));
            }
        }));
    }
    let only = &app.list.only.account;
    if only.is_some() {
        items.push(Item::act("all-agents", &icons::AGENT, texts.all_agents, |app, _, _| {
            app.limit(Only { account: None, ..app.list.only.clone() });
        }));
    }
    let others = app.accounts.iter().filter(|it| app.accounts.len() > 1 && only.as_ref() != Some(&it.id));
    items.extend(others.map(|it| {
        let (id, name) = (it.id.clone(), texts.only_agent.replace("{}", &it.name));
        Item::act(format!("only-{id}"), &icons::AGENT, name, move |app, _, _| {
            app.sidebar = true;
            app.limit(Only { account: Some(id.clone()), ..app.list.only.clone() });
        })
    }));
    items
}

/// The scripts of the project.
fn own(app: &App) -> impl Iterator<Item = Item> {
    app.actions().iter().enumerate().map(|(at, it)| {
        let run = Item::act(format!("script-{at}"), glyph(it.sign), &*it.name, move |app, _, tx| {
            app.run_action(at, tx);
        });
        run.about(&*it.command).also(&[&*it.command])
    })
}
