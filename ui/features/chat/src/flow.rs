//! A workflow: its phases, who works in them, and the program that says so.

use crucible_kit::{Button, Kind, Size, Step, Texts, duration, so_far};
use crucible_proto::{Flow, FlowAgent, FlowPhase, ItemId, ItemKind, ToolState};
use crucible_theme::{font, icons};
use rune::{El, col, icon, row, text};

use crate::view::Rows;

/// How many lines of the program are shown until the rest is asked for.
const LINES: usize = 8;

impl<S: 'static> Rows<'_, S> {
    pub(crate) fn flow(&self, id: ItemId) -> El {
        let Some(ItemKind::Flow(flow)) = self.chat.item(id).map(|it| &it.kind) else { return col() };
        let texts = self.look.texts;
        let key = id.to_string();
        let open = self.chat.is_open(&key, false);
        let mut words = format!("{} · {}", texts.workflow, flow.name);
        if let Some(agents) = agents(flow, texts) {
            words = format!("{words} · {agents}");
        }
        let head = Step {
            glyph: &icons::WORKFLOW,
            words: &words,
            running: flow.state == ToolState::Running,
            failed: flow.state == ToolState::Failed,
            when: self.at(id),
            bright: false,
            inner: false,
            open: Some(open),
        };
        let body = open.then(|| {
            let quiet =
                |it: &str| text(it.to_owned()).font(font::SMALL).color(self.look.theme.t.muted_foreground);
            let about = (!flow.about.is_empty()).then(|| quiet(&flow.about).key("about").wrap());
            let parts = flow.parts();
            let none = parts.is_empty().then(|| quiet(texts.no_agents_yet).key("none"));
            let parts = parts.into_iter().enumerate();
            let parts =
                parts.map(|(at, (phase, agents))| self.phase(phase, &agents).key(format!("phase-{at}")));
            let script = (!flow.script.trim().is_empty()).then(|| self.script(id, flow.script.trim_end()));
            col().w_full().py(4.0).gap(12.0).children(about).children(none).children(parts).children(script)
        });
        self.opening(head, key, body, Step::EDGE)
    }

    fn phase(&self, phase: Option<&FlowPhase>, agents: &[&FlowAgent]) -> El {
        let muted = self.look.theme.t.muted_foreground;
        let head = phase.map(|it| {
            let over = agents.iter().filter(|it| it.is_over()).count();
            let title = text(it.title.clone()).font(font::TINY_MEDIUM).color(muted).truncate().shrink();
            let over = text(format!("{over}/{}", agents.len())).font(font::TINY).color(muted);
            row().key("head").w_full().px(8.0).pb(2.0).gap(8.0).child(title).child(over)
        });
        let agents = agents.iter().map(|it| self.worker(it).key(it.index.to_string()));
        col().w_full().children(head).children(agents)
    }

    fn worker(&self, agent: &FlowAgent) -> El {
        let (t, texts) = (&self.look.theme.t, self.look.texts);
        let (sign, color, state) = match agent.state {
            None => (&icons::CIRCLE, t.muted_foreground, texts.workflow_waits),
            Some(ToolState::Running) => (&icons::CIRCLE_DOT, t.info_foreground, texts.says_working),
            Some(ToolState::Done) => (&icons::CIRCLE_CHECK, t.success_foreground, texts.todo_done),
            Some(ToolState::Failed) => (&icons::CIRCLE_X, t.destructive_foreground, texts.failed),
            Some(ToolState::Cancelled) => (&icons::CIRCLE_X, t.muted_foreground, texts.cancelled),
        };
        // What it came back with, else what it is to do.
        let said = if agent.result.is_empty() { &agent.task } else { &agent.result };
        let said = said.split_whitespace().collect::<Vec<_>>().join(" ").replace('`', "");
        let failed = agent.state == Some(ToolState::Failed);
        let color_of = if failed { t.destructive_foreground } else { t.muted_foreground };
        let said =
            (!said.is_empty()).then(|| text(said).key("said").font(font::TINY).color(color_of).truncate());
        let name =
            text(agent.name.clone()).key("name").font(font::SMALL_MEDIUM).color(t.foreground).truncate();
        let end = agent.ended.or((agent.state == Some(ToolState::Running)).then_some(self.now));
        let lasted = if agent.ended.is_some() { duration } else { so_far };
        let took = agent.started.zip(end).map(|(from, to)| lasted(texts, to.saturating_sub(from)));
        let took = took.map(|it| text(it).key("took").font(font::SMALL).color(t.muted_foreground));
        let about = [Some(state.to_owned()), agent.model.clone()].into_iter().flatten().collect::<Vec<_>>();
        row()
            .w_full()
            .px(8.0)
            .py(6.0)
            .gap(10.0)
            .center_y()
            .label(format!("{}: {state}", agent.name))
            .help(about.join(" · "))
            .child(icon(sign, 14.0).color(color).a11y_hidden())
            .child(col().key("words").grow(1.0).min_w(0.0).child(name).children(said))
            .children(took)
    }

    fn script(&self, id: ItemId, script: &str) -> El {
        let (theme, texts) = (&self.look.theme, self.look.texts);
        let key = format!("script-{id}");
        let long = script.lines().count() > LINES;
        let whole = !long || self.chat.is_open(&key, false);
        let shown =
            script.lines().take(if whole { usize::MAX } else { LINES }).collect::<Vec<_>>().join("\n");
        // Longer than any fence in it.
        let fence = "`".repeat(script.split(|it| it != '`').map(str::len).max().unwrap_or(0).max(2) + 1);
        let code = self.prose(&key, &format!("{fence}javascript\n{shown}\n{fence}"), false, theme.markdown());
        let write = self.access.write;
        let more = long.then(|| {
            let says = if whole { texts.show_less } else { texts.show_full_script };
            let more = Button::new(says).kind(Kind::GhostMuted).size(Size::Xs);
            let more = more.build(self.look, move |state: &mut S| write(state).toggle(&key, false));
            row().child(more.key("more"))
        });
        col().key("script").w_full().gap(4.0).child(code.build(&theme.kit)).children(more)
    }
}

/// "3 agents · 1 working · 2 done"
fn agents(flow: &Flow, texts: &Texts) -> Option<String> {
    let count =
        |state: &[Option<ToolState>]| flow.agents.iter().filter(|it| state.contains(&it.state)).count();
    let all = flow.agents.len();
    let parts = [
        (texts.agents_working, count(&[None, Some(ToolState::Running)])),
        (texts.agents_done, count(&[Some(ToolState::Done)])),
        (texts.agents_failed, count(&[Some(ToolState::Failed)])),
        (texts.agents_stopped, count(&[Some(ToolState::Cancelled)])),
    ];
    let parts = parts.into_iter().filter(|it| it.1 > 0).map(|(says, n)| says.replace("{}", &n.to_string()));
    (all > 0).then(|| [(texts.flow_agents)(all)].into_iter().chain(parts).collect::<Vec<_>>().join(" · "))
}
