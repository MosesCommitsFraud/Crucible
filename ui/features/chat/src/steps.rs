//! What the agent did between two things it said: one line each, and one for several together.

use std::collections::BTreeSet;

use crucible_kit::{Step, Texts, clock};
use crucible_proto::{Item, ItemId, ItemKind, Tool, ToolClass, ToolState};
use crucible_theme::icons;
use rune::{El, Icon, ScrollSpec, Spring, col, row};

use crate::Chat;
use crate::rows::Row;
use crate::view::Rows;

/// How far the parts of a step are indented.
const INDENT: f32 = 16.0;
/// How high they get before they scroll.
const HIGHEST: f32 = 288.0;

impl<S: 'static> Rows<'_, S> {
    /// Whether these are the last steps of an agent that still works, where something else says what it does.
    pub(crate) fn is_going_on(&self, ids: &[ItemId]) -> bool {
        let steps = self.chat.rows.iter().rev().find(|it| !matches!(it, Row::Working(_)));
        let failed = |id: &ItemId| self.tool_of(*id).is_some_and(|it| it.state == ToolState::Failed);
        let is_last = matches!(steps, Some(Row::Steps(last)) if last == ids);
        !self.access.says_status && self.chat.working() && is_last && !ids.last().is_some_and(failed)
    }

    /// Those, as one small line until somebody wants to see them.
    pub(crate) fn activity(&self, state: &S, key: String, ids: &[ItemId]) -> El {
        let open = self.chat.is_open(&key, false);
        let line = self.disclosure(key, self.look.texts.activity.to_owned(), open).key("head");
        col().w_full().child(line).children(open.then(|| self.each(state, ids)))
    }

    /// Each step by itself. While they go on, the newest is what matters.
    fn each(&self, state: &S, ids: &[ItemId]) -> El {
        let parts = ids.iter().map(|id| self.step(state, *id, true).key(format!("in-{id}")));
        let goes_on = ids.iter().any(|id| self.runs(*id));
        let scroll = if goes_on { ScrollSpec::stick_bottom() } else { ScrollSpec::default() };
        let parts = col().key("parts").w_full().px(2.0).gap(4.0).children(parts);
        col().key("list").w_full().max_h(HIGHEST).scroll(scroll).child(parts)
    }

    /// Closed it is one sentence; while it goes on, that is about what happens right now.
    pub(crate) fn steps(&self, state: &S, key: String, ids: &[ItemId]) -> El {
        if let [id] = ids {
            return self.step(state, *id, false);
        }
        let now = ids.iter().rev().find(|id| self.runs(**id));
        let tools: Vec<_> = ids.iter().filter_map(|id| self.tool_of(*id)).collect();
        let words = match now {
            Some(now) => self.live_label(*now),
            None if tools.is_empty() => self.look.texts.thoughts.replace("{}", &ids.len().to_string()),
            None => summary(&tools, self.look.texts),
        };
        let open = self.chat.is_open(&key, false);
        let head = Step {
            glyph: now.map_or_else(|| shared_sign(&tools), |id| self.sign_of(*id)),
            words: &words,
            running: now.is_some(),
            failed: now.is_none() && tools.iter().any(|it| it.state == ToolState::Failed),
            when: ids.last().and_then(|id| self.at(*id)),
            bright: false,
            inner: false,
            open: Some(open),
        };
        let body = open.then(|| self.each(state, ids));
        self.opening(head, key, body, INDENT)
    }

    /// One thought or one tool. `inner` says that it stands among the parts of a step.
    pub(crate) fn step(&self, state: &S, id: ItemId, inner: bool) -> El {
        let Some(Item { kind, .. }) = self.chat.item(id) else { return col() };
        let (running, tool) = (self.runs(id), self.tool_of(id));
        let words = if running { self.live_label(id) } else { self.label(id) };
        let key = format!("step-{id}");
        let readable = match (kind, tool) {
            (ItemKind::Thinking { text, .. }, _) => !text.trim().is_empty(),
            (_, Some(tool)) if tool.diff.is_some() || !tool.images.is_empty() => true,
            (_, Some(tool)) if tool.class == ToolClass::Command => !running || !tool.output.trim().is_empty(),
            (_, Some(tool)) => !tool.output.trim().is_empty(),
            _ => false,
        };
        let open = readable && self.chat.is_open(&key, false);
        let head = Step {
            glyph: self.sign_of(id),
            words: &words,
            running,
            failed: tool.is_some_and(|it| it.state == ToolState::Failed),
            when: self.at(id),
            bright: tool.is_some_and(|it| it.class == ToolClass::Todo) && self.chat.working(),
            inner,
            open: readable.then_some(open),
        };
        let body = open.then(|| match (kind, tool) {
            (ItemKind::Thinking { text, done }, _) => self.thought(id, text, *done),
            (_, Some(tool)) if tool.class == ToolClass::Todo => self.todos(tool),
            (_, Some(tool)) if tool.diff.is_some() => self.change(state, id, tool),
            (_, Some(tool)) => self.output(state, id, tool),
            _ => col(),
        });
        self.opening(head, key, body, if inner { Step::INNER_EDGE } else { Step::EDGE })
    }

    /// Whether this still goes on.
    fn runs(&self, id: ItemId) -> bool {
        match self.chat.item(id).map(|it| &it.kind) {
            Some(ItemKind::Thinking { done, .. }) => self.chat.working() && !done,
            Some(ItemKind::Tool(tool)) => tool.state == ToolState::Running,
            _ => false,
        }
    }

    /// What a step that is over was.
    pub(crate) fn label(&self, id: ItemId) -> String {
        label(self.chat, self.look.texts, id)
    }

    /// What a step does right now.
    fn live_label(&self, id: ItemId) -> String {
        live_label(self.chat, self.look.texts, id)
    }

    fn sign_of(&self, id: ItemId) -> &'static Icon {
        self.tool_of(id).map_or(&icons::BRAIN, sign)
    }

    /// When it was, on the clock of the user.
    pub(crate) fn at(&self, id: ItemId) -> Option<String> {
        let item = self.chat.item(id)?;
        Some(clock(self.look.texts, item.started.or_else(|| id.made())?, self.now))
    }

    /// A step with what it shows when open.
    pub(crate) fn opening(&self, head: Step<'_>, key: String, body: Option<El>, inset: f32) -> El {
        let (write, opens) = (self.access.write, head.open.is_some());
        let head = head.build(self.look, move |state: &mut S| write(state).toggle(&key, false)).key("head");
        let open = body.is_some();
        let body = body.map(|body| row().key("body").w_full().pl(inset).child(body.grow(1.0).min_w(0.0)));
        // It is there while closed as well, so that it can grow.
        let fold = opens.then(|| {
            col().key("fold").w_full().animated_height_auto(open, Spring::new(0.25, 0.0)).children(body)
        });
        col().w_full().child(head).children(fold)
    }

    pub(crate) fn tool_of(&self, id: ItemId) -> Option<&Tool> {
        self.chat.tool(id)
    }
}

/// What a step that is over was.
fn label(chat: &Chat, texts: &Texts, id: ItemId) -> String {
    let Some(tool) = chat.tool(id) else {
        let thought = match chat.item(id).map(|it| &it.kind) {
            Some(ItemKind::Thinking { text, .. }) => one_line(&text.replace("**", "")),
            _ => String::new(),
        };
        return if thought.is_empty() { texts.thought.into() } else { thought };
    };
    let named = |form: &str| form.replace("{}", &one_line(&tool.title));
    let failed = tool.state == ToolState::Failed;
    match tool.class {
        ToolClass::Todo => todo_label(texts, tool),
        _ if tool.title.trim().is_empty() => tool.name.clone(),
        ToolClass::Read => named(texts.read_it),
        ToolClass::Search => named(texts.searched_it),
        ToolClass::Edit if failed && is_new(tool) => named(texts.not_created),
        ToolClass::Edit if failed => named(texts.not_edited),
        ToolClass::Edit if is_new(tool) => named(texts.created_it),
        ToolClass::Edit => named(texts.edited_it),
        ToolClass::Other if tool.title != tool.name => {
            format!("{}: {}", tool.name, one_line(&tool.title))
        }
        _ => one_line(&tool.title),
    }
}

/// What a step does right now.
pub(crate) fn live_label(chat: &Chat, texts: &Texts, id: ItemId) -> String {
    let Some(tool) = chat.tool(id) else { return texts.thinking.into() };
    match tool.class {
        ToolClass::Command => match program(&tool.title) {
            Some(program) => texts.running_it.replace("{}", program),
            None => texts.running_command.into(),
        },
        ToolClass::Edit if !tool.title.is_empty() => {
            let form = if is_new(tool) { texts.creating_it } else { texts.editing_it };
            form.replace("{}", &tool.title)
        }
        _ => label(chat, texts, id),
    }
}

/// How far the agent is with its list, and what it is at.
fn todo_label(texts: &Texts, tool: &Tool) -> String {
    let todos: Vec<_> = tool.output.lines().filter_map(crate::progress::todo).collect();
    if todos.is_empty() {
        return texts.todo.into();
    }
    let done = todos.iter().filter(|it| it.mark == crate::Mark::Done).count();
    let said = texts.tasks_done.replace("{}", &format!("{done}/{}", todos.len()));
    match todos.iter().find(|it| it.mark == crate::Mark::Current) {
        Some(now) => format!("{said} · {}", now.text),
        None => said,
    }
}

pub(crate) fn sign(tool: &Tool) -> &'static Icon {
    match tool.class {
        ToolClass::Read => &icons::EYE,
        ToolClass::Search => &icons::SEARCH,
        ToolClass::Edit => &icons::SQUARE_PEN,
        ToolClass::Command => &icons::TERMINAL,
        ToolClass::Web => &icons::GLOBE,
        ToolClass::Todo => &icons::LIST_TODO,
        ToolClass::Task => &icons::AGENT,
        ToolClass::Other => &icons::WRENCH,
    }
}

/// The sign of what they all are, or of work in general.
fn shared_sign(tools: &[&Tool]) -> &'static Icon {
    match tools {
        [] => &icons::BRAIN,
        [first, rest @ ..] if rest.iter().all(|it| it.class == first.class) => sign(first),
        _ => &icons::HAMMER,
    }
}

/// Whether it made the file that it is about.
fn is_new(tool: &Tool) -> bool {
    tool.diff.as_ref().is_some_and(|it| it.lines().any(|it| it == "--- /dev/null"))
}

/// What a command runs, without its folder and what it is given.
fn program(command: &str) -> Option<&str> {
    let word = command.split_whitespace().find(|it| !it.contains('='))?;
    let name = word.trim_matches(['"', '\'']).rsplit(['/', '\\']).next()?;
    (!name.is_empty()).then_some(name)
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Sums up steps that are done: the two kinds that say the most by their names, and how many others there were.
pub(crate) fn summary(tools: &[&Tool], texts: &Texts) -> String {
    let mut kinds: Vec<ToolClass> = Vec::new();
    for tool in tools {
        if !kinds.contains(&tool.class) {
            kinds.push(tool.class);
        }
    }
    let of = |class: ToolClass| tools.iter().filter(move |it| it.class == class);
    let weight = |class: &ToolClass| match class {
        ToolClass::Edit | ToolClass::Command => 0,
        ToolClass::Read | ToolClass::Search | ToolClass::Web => 1,
        _ => 2,
    };
    let mut first: Vec<_> = kinds.iter().copied().enumerate().collect();
    first.sort_by_key(|(place, class)| (weight(class), *place));
    first.truncate(2);
    first.sort_by_key(|it| it.0);
    let files = |class| of(class).map(|it| &it.title).collect::<BTreeSet<_>>().len();
    let mut parts: Vec<String> = first
        .iter()
        .map(|(_, class)| match class {
            ToolClass::Edit => (texts.files_edited)(files(*class)),
            ToolClass::Command => (texts.commands)(of(*class).count()),
            ToolClass::Read => (texts.files_read)(files(*class)),
            ToolClass::Search => (texts.code_searches)(of(*class).count()),
            ToolClass::Web => (texts.web_searches)(of(*class).count()),
            _ => (texts.tools_used)(of(*class).count()),
        })
        .collect();
    let others = tools.iter().filter(|it| !first.iter().any(|(_, class)| *class == it.class)).count();
    if others > 0 {
        parts.push((texts.other_actions)(others));
    }
    for part in parts.iter_mut().skip(1) {
        *part = continued(part);
    }
    match &parts[..] {
        [one] => one.clone(),
        [one, two] => texts.and.replacen("{}", one, 1).replacen("{}", two, 1),
        [one, two, rest] => {
            texts.and_last.replacen("{}", &format!("{one}, {two}"), 1).replacen("{}", rest, 1)
        }
        _ => String::new(),
    }
}

/// The same within a sentence. A German one begins with a number or a noun, which stay as they are.
fn continued(part: &str) -> String {
    let mut letters = part.chars();
    letters.next().map_or_else(String::new, |first| first.to_lowercase().chain(letters).collect())
}
