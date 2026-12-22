//! What is done without anybody having asked for it.

use crucible_proto::{Chores, ChoresWay};
use rune::Key;

use super::{Window, texts, with_daemon};
use crate::app::App;
use crate::settings::Page;

fn page(profile: &crucible_client::Profile) -> Window {
    let mut window = Window::connected(profile);
    window.rt.update(|app, _| app.show_page(Page::Threads));
    window.until(|app| app.agents.care.upkeep.is_some());
    window
}

fn is(app: &App, chores: Chores, every: u32) -> bool {
    app.state.terms.chores == chores && app.agents.care.upkeep.is_some_and(|it| it.every == every)
}

fn whole(app: &App, way: ChoresWay) -> bool {
    is(app, way.chores(), way.every())
}

#[test]
fn one_choice_says_how_much_is_done_unasked() {
    with_daemon(|profile| {
        let mut window = page(profile);
        window.choose("chores", 2);
        window.until(|app| whole(app, ChoresWay::Saver));
        window.settle();
        assert!(window.shows(texts().chores_saver_detail));
        assert!(whole(&page(profile).rt.state, ChoresWay::Saver), "the daemon keeps it");
        window.click("/chores/about/named/reset");
        window.until(|app| whole(app, ChoresWay::Balanced));
    });
}

#[test]
fn each_part_of_it_can_be_set_by_itself() {
    with_daemon(|profile| {
        let mut window = page(profile);
        // The last choice opens the dialog and changes nothing yet.
        window.choose("chores", 3);
        assert!(window.shows(texts().chores_why));
        assert!(whole(&window.rt.state, ChoresWay::Balanced));
        window.click("/battery/choice");
        window.until(|app| app.state.terms.chores.battery);
        window.settle();
        // Another way keeps that and takes the rest along.
        window.choose("chores-way", 1);
        let own = Chores { battery: true, ..ChoresWay::Performance.chores() };
        window.until(|app| is(app, own, 60));
        window.click("/fetch/seconds/field/more");
        window.until(|app| app.state.terms.chores.fetch == 20);
        window.settle();
        window.click("/fetch/seconds/field/number");
        window.command('a');
        window.press(Key::Text("42".into()));
        window.press(Key::Enter);
        window.until(|app| app.state.terms.chores.fetch == 42);
        window.settle();
        window.click("/fetch/seconds/field/less");
        window.until(|app| app.state.terms.chores.fetch == 40);
        window.click("/buttons/done");
        window.settle();
        assert!(!window.shows(texts().chores_why));
        let said = texts().chores_own.replacen("{}", texts().chores_performance, 1);
        assert!(window.shows(&said));
        window.click("/chores/control/configure");
        window.settle();
        window.click("/buttons/reset");
        window.until(|app| whole(app, ChoresWay::Balanced));
    });
}
