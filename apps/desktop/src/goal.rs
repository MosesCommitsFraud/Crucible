//! What the agent works toward, at the end of the conversation.

use crucible_kit::{Look, duration};
use crucible_proto::{Command, Delivery, GOAL, Goal, GoalState, Thread, ThreadId};
use crucible_theme::{font, icons};
use rune::{El, row, text};

use crate::app::App;
use crate::background::{act, line, quiet};
use crate::info::tokens;

impl App {
    fn wish_of_goal(&mut self, thread: ThreadId, wish: &str) {
        let text = format!("{GOAL} {wish}");
        self.run(Command::Send { thread, text, attachments: Vec::new(), delivery: Delivery::Steer });
    }
}

/// Whether the agent works on until its goal is reached.
pub fn pursued(thread: &Thread) -> bool {
    thread.goal.as_ref().is_some_and(|it| it.state == GoalState::Active)
}

pub fn shown(app: &App, look: &Look) -> Option<El> {
    let (texts, thread) = (look.texts, app.thread()?);
    let goal = thread.goal.as_ref()?;
    let works = app.state.active_turn(thread.id).is_some();
    let mut said = vec![title(goal, works, look).to_owned()];
    said.extend(used(goal, look));
    let muted = look.theme.t.muted_foreground;
    let faint = muted.alpha(muted.a * if look.theme.dark { 0.6 } else { 0.8 });
    let objective = goal.objective.split_whitespace().collect::<Vec<_>>().join(" ");
    let objective = text(objective).key("objective").font(font::SMALL).color(faint).truncate().shrink();
    let id = thread.id;
    // Claude Code only knows how to drop one.
    let resumes = !works
        && !matches!(goal.state, GoalState::Active | GoalState::Complete | GoalState::Unknown)
        && app.account_of(thread).is_some_and(|it| it.provider == "codex");
    let resume = resumes.then(|| {
        [
            act("resume", texts.resume_goal, look)
                .on_press(move |app: &mut App| app.wish_of_goal(id, "resume")),
            quiet("·", look).key("dot").a11y_hidden(),
        ]
    });
    let clear =
        act("clear", texts.clear_goal, look).on_press(move |app: &mut App| app.wish_of_goal(id, "clear"));
    let actions = row().key("actions").pl(6.0).gap(6.0).children(resume.into_iter().flatten()).child(clear);
    let title = quiet(&said.join(" · "), look).key("title").help(goal.objective.clone());
    Some(line(&icons::TARGET, 1.0, look).key("goal").child(title).child(objective).child(actions))
}

fn title(goal: &Goal, works: bool, look: &Look) -> &'static str {
    let texts = look.texts;
    match goal.state {
        GoalState::Active if works => texts.goal_pursued,
        GoalState::Active | GoalState::Unknown => texts.goal_set,
        GoalState::Paused => texts.goal_paused,
        GoalState::Blocked => texts.goal_blocked,
        GoalState::UsageLimited => texts.goal_limited,
        GoalState::BudgetLimited => texts.goal_spent,
        GoalState::Complete => texts.goal_reached,
    }
}

/// What it took so far.
fn used(goal: &Goal, look: &Look) -> Vec<String> {
    let texts = look.texts;
    let took = goal.tokens.filter(|it| *it > 0).map(|it| {
        let took = tokens(it, texts);
        let of =
            |budget| texts.goal_tokens_of.replacen("{}", &took, 1).replacen("{}", &tokens(budget, texts), 1);
        goal.budget.map_or_else(|| texts.goal_tokens.replacen("{}", &took, 1), of)
    });
    let lasted = goal.seconds.filter(|it| *it >= 60).map(|it| duration(texts, it * 1000));
    let checks = goal.checks.filter(|it| *it > 0);
    let checks = checks.map(|it| (texts.goal_checks)(usize::try_from(it).unwrap_or(usize::MAX)));
    [took, lasted, checks].into_iter().flatten().collect()
}
