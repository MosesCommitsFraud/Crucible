//! What Git knows of the made-up threads, and the card beside the chat with all it can show.

use crucible_proto::*;

use super::NOW;
use crate::app::App;
use crate::commit::Leaving;
use crate::info::items::Item;

const FLAKY: &str = include_str!("flaky-test.patch");

fn patch(file: &str, added: usize, removed: usize) -> String {
    let lines = |sign: &str, count| (0..count).map(|it| format!("{sign}line {it}\n")).collect::<String>();
    format!(
        "diff --git a/{file} b/{file}\n--- a/{file}\n+++ b/{file}\n@@ -1,{removed} +1,{added} @@\n{}{}",
        lines("-", removed),
        lines("+", added)
    )
}

pub fn fill(app: &mut App, title: &str) {
    // The patch, whether it is committed, and how the checks of the pull request went.
    let (patch, committed, checks) = match title {
        "Sync offline edits on reconnect" => (super::harbor::PATCH.to_owned(), false, Checks::default()),
        "Fix the flaky checkout test" => (FLAKY.to_owned(), true, checks(3, 0)),
        "Rate limit the public search endpoint" => (patch("src/rate-limit.ts", 10, 0), false, checks(0, 0)),
        "Speed up zsh startup" => (patch("zsh/.zshrc", 2, 2), false, checks(0, 0)),
        "Cache search results" => (String::new(), true, checks(0, 0)),
        "Dark mode for the notes editor" => (patch("src/theme.css", 3, 2), true, checks(0, 0)),
        "Upgrade to Node 24" => (patch(".node-version", 1, 1), true, checks(2, 1)),
        _ => return,
    };
    let Some(thread) = app.open else { return };
    let empty = patch.is_empty();
    app.review.show(Some(Changes { patch, cut: false, ..Changes::default() }));
    let branch = app.thread().and_then(|it| it.branch.clone());
    let hosted = branch.is_some();
    let commit = Commit { id: "1".into(), title: title.into(), credits_agent: false };
    let found = Outgoing {
        upstream: None,
        behind: 0,
        branch: branch.or(Some("main".into())),
        uncommitted: !committed,
        commits: Vec::new(),
        remote: hosted.then(|| "origin".into()),
        onto: hosted.then(|| "main".into()),
        beyond: (hosted && committed && !empty).then_some(commit).into_iter().collect(),
        large: Vec::new(),
        pushed_large: Vec::new(),
        guarded: None,
        github: hosted,
        fresh: false,
    };
    app.leaving = Some(Leaving { found, ..Leaving::default() });
    let pull = app.list.pulls.get(&thread).cloned().map(|it| Pull {
        checks,
        title: if title.starts_with("Fix") {
            "Remove the sleep from the checkout test".into()
        } else {
            it.title.clone()
        },
        ..it
    });
    app.no_pull = pull.is_none().then_some(thread);
    app.pull = pull.map(|it| (thread, it));
}

fn checks(passed: u32, failed: u32) -> Checks {
    Checks { passed, failed, pending: 0 }
}

/// Shows everything, as if the account had said its limits and the computer how busy it is.
pub fn all_details(app: &mut App) {
    for item in [Item::Usage, Item::Context, Item::MachineLoad] {
        app.settings.details.set(item, true);
    }
    // Only what an agent knows of can be summed up by it.
    if let Some(thread) = app.open.and_then(|it| app.state.threads.get_mut(&it)) {
        thread.native = Some("it had begun".into());
    }
    const HOUR: Time = 60 * super::MINUTE;
    let limit = |window: &str, used, left: Time| Limit {
        window: window.into(),
        lasts: None,
        used: Some(used),
        resets: Some(NOW + left),
        warned: false,
        reached: false,
    };
    let account = app.thread().map(|it| it.account.clone());
    if let Some(account) = app.accounts.iter_mut().find(|it| Some(&it.id) == account.as_ref()) {
        account.limits =
            vec![limit("five_hour", 0.38, 140 * super::MINUTE), limit("seven_day", 0.61, 77 * HOUR)];
        account.limits_at = Some(NOW);
    }
    const GB: u64 = 1_000_000_000;
    app.machine.load = Some(Load {
        system: "Windows 11".into(),
        cpu: 60,
        memory_used: 23_700_000_000,
        memory_total: 61_600_000_000,
        disk_free: 1430 * GB,
        disk_total: 3670 * GB,
        up: 3600,
        wake: Vec::new(),
        cpus: 24,
        shape: Some(crucible_proto::Shape::Desktop),
        ..Load::default()
    });
}
