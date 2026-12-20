use std::collections::BTreeSet;

use crucible_kit::{
    Link, Look, Place, Step, block, button, counts, file, file_name, icon_button, is_web, picture, shimmer,
};
use crucible_proto::{Item, ItemId, ItemKind, Time, Tool, ToolClass, ToolState, TurnId, TurnState};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, GrowthSpec, Icon, ScrollSpec, Spring, Tx, col, el, icon, row, spacer, text};
use rune_kit::diff::DiffView;
use rune_kit::{Case, Highlight, Markdown, markdown};

use crate::rows::Row;
use crate::{Access, Chat};

/// The most of a tool's output that is laid out. The rest is still in the daemon.
const SHOWN_OUTPUT: usize = 20_000;
/// The key of what scrolls the conversation.
pub(crate) const TRANSCRIPT: &str = "transcript";
/// A change with more lines than this is cut off at first,
const LONG_CHANGE: usize = 20;
/// at this height.
const CUT_OFF: f32 = 260.0;
/// How high the images of a message are.
const PICTURE: f32 = 140.0;

/// The whole conversation, following its end while the user is there.
/// What still runs is timed up to `now`. `after` comes below the last line and moves along with it.
pub fn transcript<S: 'static>(chat: &Chat, look: &Look, now: Time, access: Access<S>, after: Vec<El>) -> El {
    let look = look.clone();
    let read = access.read;
    let after = (!after.is_empty()).then(|| {
        row()
            .key("after")
            .w_full()
            .px(24.0)
            .pb(24.0)
            .justify_center()
            .child(col().w_full().max_w(look.chat).shrink().gap(6.0).children(after))
    });
    col()
        .key(TRANSCRIPT)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::stick_bottom())
        // The text does not break off hard above where the user writes.
        .child(col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(
            chat.rows.len(),
            60.0,
            move |state: &S, index| read(state).rows.get(index).map(Row::key).unwrap_or_default().into(),
            move |state: &S, index| {
                let chat = read(state);
                let Some(shown) = chat.rows.get(index) else { return col() };
                let next = chat.rows.get(index + 1);
                let closes = match next {
                    Some(next) => matches!(next, Row::User(_) | Row::OnItsOwn(_) | Row::Changed(_)),
                    None => !chat.working(),
                };
                let mut content = Rows { chat, look: &look, now, access }.row(state, shown, closes);
                // What was gone to from elsewhere is marked as a whole. A search marks its words.
                let whole = !chat.finds_words();
                if whole && matches!(shown, Row::User(it) | Row::Answer(it) if chat.sought.is_some_and(|sought| sought.1 == *it)) {
                    content = content.fill(look.theme.kit.find_highlight_colors().bg).radius(size::MESSAGE_RADIUS);
                }
                let space = match shown {
                    Row::User(_) => (if index == 0 { 24.0 } else { 20.0 }, 12.0),
                    Row::Answer(_) => (6.0, 6.0),
                    _ => (3.0, 3.0),
                };
                let last = if index + 1 == chat.rows.len() { 24.0 } else { 0.0 };
                row()
                    .w_full()
                    .px(24.0)
                    .pt(space.0)
                    .pb(space.1 + last)
                    .justify_center()
                    .child(content.w_full().max_w(look.chat).shrink())
            },
        ))
        .children(after)
}

/// How a step reads.
#[derive(Default)]
struct Said<'a> {
    title: &'a str,
    detail: String,
    code: bool,
}

pub(crate) struct Rows<'a, S> {
    pub(crate) chat: &'a Chat,
    pub(crate) look: &'a Look,
    now: Time,
    pub(crate) access: Access<S>,
}

impl<S: 'static> Rows<'_, S> {
    /// `last` says that nothing of the same turn comes after it.
    fn row(&self, state: &S, shown: &Row, last: bool) -> El {
        match shown {
            Row::User(id) => self.user(state, *id),
            Row::Answer(id) => self.answer(*id, last),
            Row::Steps(ids) => self.steps(state, shown.key(), ids),
            Row::Task(id, children) => self.task(*id, children),
            Row::Notice(id) => self.notice(*id),
            Row::OnItsOwn(_) => self.line(None, self.look.texts.on_its_own, false),
            Row::Worked(turn) => self.worked(shown.key(), *turn),
            Row::Working(_) => self.working(),
            Row::Ended(turn) => self.ended(*turn),
            Row::Changed(turn) => self.changed(state, *turn),
        }
    }

    fn user(&self, state: &S, id: ItemId) -> El {
        let Some(Item { kind: ItemKind::User { text: said, attachments }, turn, .. }) = self.chat.item(id)
        else {
            return col();
        };
        let theme = &self.look.theme;
        let bubble = col()
            .max_w(self.look.chat * 0.85)
            .shrink()
            .px(14.0)
            .py(9.0)
            .radius(size::MESSAGE_RADIUS)
            .fill(theme.raised)
            .gap(8.0)
            .children((!attachments.is_empty()).then(|| {
                let shown = attachments.iter().map(|it| {
                    let shown = if it.image {
                        let (enlarge, image) = (self.access.enlarge, it.clone());
                        picture(self.look, &it.name, (self.access.picture)(state, &it.path).as_ref(), PICTURE)
                            .cursor(Cursor::Pointer)
                            .role("button")
                            .focusable(true)
                            .on_press(move |state: &mut S| enlarge(state, image.clone()))
                    } else {
                        file(self.look, &it.path)
                    };
                    shown.key(it.path.clone())
                });
                row().key("attached").gap(8.0).flex_wrap().children(shown)
            }))
            .children((!said.is_empty()).then(|| {
                let found = self.chat.found_in(id).map(|(words, current)| {
                    Chat::found_where(words, said)
                        .into_iter()
                        .map(move |it| theme.kit.find_highlight(it, current))
                });
                text(said.clone())
                    .font(font::CHAT)
                    .color(theme.text)
                    .wrap()
                    .wrap_anywhere()
                    .selectable(true)
                    .text_highlights(found.into_iter().flatten())
            }));
        let (turn, go_back, keep) = (*turn, self.access.go_back, self.access.keep);
        let (can_go_back, kept) = ((self.access.can_go_back)(state), (self.access.is_kept)(state, turn));
        // What was added to a turn under way has no place of its own to go back to.
        let begins = self.chat.items().iter().find(|it| it.turn == turn).is_some_and(|it| it.id == id);
        let rewinds = begins && (self.access.can_rewind)(state, turn);
        let hidden = |glyph, name: &str, key: &str| {
            icon_button(self.look, glyph, name).key(key).group_opacity(0.0, 1.0)
        };
        let (rewind, fork) = (self.access.rewind, self.access.fork);
        let texts = self.look.texts;
        let ways = rewinds.then(|| {
            [
                hidden(&icons::GIT_FORK, texts.fork, "fork").on_press(move |state: &mut S| fork(state, turn)),
                hidden(&icons::ARROW_BACK_UP, texts.rewind, "rewind")
                    .on_press(move |state: &mut S, tx: &mut Tx| rewind(state, turn, tx)),
            ]
        });
        let words = said.clone();
        let copy = (!words.is_empty()).then(|| {
            hidden(&icons::COPY, texts.copy_message, "copy")
                .on_press(move |_: &mut S, tx: &mut Tx| tx.copy(words.clone()))
        });
        // Going back offers the files as well.
        let back = (can_go_back && !rewinds).then(|| {
            icon_button(self.look, &icons::ARROW_BACK_UP, self.look.texts.restore)
                .key("go-back")
                .group_opacity(0.0, 1.0)
                .on_press(move |state: &mut S| go_back(state, turn))
        });
        let can_branch_off = (self.access.can_branch_off)(state);
        let branch_off = self.access.branch_off;
        let off = can_branch_off.then(|| {
            icon_button(self.look, &icons::GIT_BRANCH, self.look.texts.branch_off)
                .key("branch-off")
                .group_opacity(0.0, 1.0)
                .on_press(move |state: &mut S| branch_off(state, turn))
        });
        let pin = (can_go_back || can_branch_off || kept).then(|| {
            let texts = self.look.texts;
            let name = if kept { texts.forget_files } else { texts.keep_files };
            icon_button(self.look, &icons::PIN, name)
                .key("keep")
                .group_opacity(if kept { 1.0 } else { 0.0 }, 1.0)
                .on_press(move |state: &mut S| keep(state, turn))
        });
        row()
            .hover_group()
            .justify_end()
            .center_y()
            .gap(4.0)
            .children(pin)
            .children(back)
            .children(off)
            .children(ways.into_iter().flatten())
            .children(copy)
            .child(bubble)
    }

    fn answer(&self, id: ItemId, last: bool) -> El {
        let Some(Item { kind: ItemKind::Text { text }, .. }) = self.chat.item(id) else { return col() };
        let streaming = self.chat.working() && self.chat.items().last().is_some_and(|it| it.id == id);
        let mut shown = self.markdown(id, text, streaming).style(self.look.theme.markdown());
        if let Some((words, current)) = self.chat.found_in(id) {
            let paint = if current { Highlight::current() } else { Highlight::new() };
            shown = shown.highlights(
                markdown::find(text, words, Case::Insensitive).into_iter().map(|it| (it, paint.clone())),
            );
        }
        let shown = shown.build(&self.look.theme.kit);
        if !last {
            return shown;
        }
        let said = text.clone();
        let copy = icon_button(self.look, &icons::COPY, self.look.texts.copy_answer)
            .key("copy")
            .ml(-7.0)
            .group_opacity(0.0, 1.0)
            .on_press(move |_: &mut S, tx: &mut Tx| tx.copy(said.clone()));
        col().hover_group().gap(2.0).child(shown).child(row().child(copy))
    }

    fn markdown(&self, id: ItemId, text: &str, streaming: bool) -> Markdown {
        let follow = self.access.follow;
        Markdown::new(text)
            .key(format!("md-{id}"))
            .streaming(streaming)
            .selectable(true)
            .scroll_wide(true)
            // Agents may quote anything, so nothing else opens.
            .link_targets(|url| mentioned(url).is_some())
            .code_link(self.look.theme.text, |code| Place::read(code).map(|_| code.to_owned()))
            .on_link_key(0)
            .on_link_tx(move |state: &mut S, url, tx: &mut Tx| {
                if let Some(link) = mentioned(url) {
                    follow(state, link, tx);
                }
            })
    }

    /// What was done between two things that were said. Closed it is one sentence; while it goes on, that is about
    /// what happens right now.
    fn steps(&self, state: &S, key: String, ids: &[ItemId]) -> El {
        if let [id] = ids {
            return self.step(state, *id, false);
        }
        let running = ids.last().is_some_and(|id| self.runs(*id));
        let open = self.chat.is_open(&key, false);
        let said = self.sentence(ids);
        let now = ids.last().filter(|_| running).map(|id| self.said(*id));
        let (title, detail, code) = match &now {
            Some(now) => (now.title, now.detail.as_str(), now.code),
            None => ("", said.as_str(), false),
        };
        let time = self.time(ids);
        let head = Step { glyph: None, title, detail, code, running, failed: false, time, open: Some(open) };
        let body = open.then(|| {
            col().children(ids.iter().map(|id| self.step(state, *id, true).key(format!("in-{id}"))))
        });
        self.opening(head, key, false, body, 0.0)
    }

    /// Whether this still goes on.
    fn runs(&self, id: ItemId) -> bool {
        match self.chat.item(id).map(|it| &it.kind) {
            Some(ItemKind::Thinking { done, .. }) => self.chat.working() && !done,
            Some(ItemKind::Tool(tool)) => tool.state == ToolState::Running,
            _ => false,
        }
    }

    /// Sums up steps that are done.
    fn sentence(&self, ids: &[ItemId]) -> String {
        let texts = self.look.texts;
        let tools: Vec<_> = ids.iter().filter_map(|id| self.tool(*id)).collect();
        if tools.is_empty() {
            return self.thought_for(ids);
        }
        let of = |class: ToolClass| tools.iter().filter(move |it| it.class == class);
        let files = |class| of(class).map(|it| &it.title).collect::<BTreeSet<_>>();
        let (changed, read) = (files(ToolClass::Edit), files(ToolClass::Read));
        let (searches, commands) = (of(ToolClass::Search).count(), of(ToolClass::Command).count());
        let counted = [ToolClass::Edit, ToolClass::Read, ToolClass::Search, ToolClass::Command];
        let others = tools.iter().filter(|it| !counted.contains(&it.class)).count();
        let failed = tools.iter().filter(|it| it.state == ToolState::Failed).count();
        let one = changed.first().filter(|_| changed.len() == 1).map(|it| last_part(it));
        let mut parts = Vec::new();
        match one {
            Some(name) => parts.push(texts.edited.replace("{}", name)),
            None if !changed.is_empty() => parts.push((texts.files_edited)(changed.len())),
            None => {}
        }
        let more = [
            (read.len(), texts.files_read),
            (searches, texts.searches),
            (commands, texts.commands),
            (others, texts.steps),
            (failed, texts.failed_steps),
        ];
        parts.extend(more.into_iter().filter(|it| it.0 > 0).map(|(count, name)| name(count)));
        let said = parts.join(", ");
        // The name of a file stays as it is.
        if one.is_some_and(|it| said.starts_with(it)) { said } else { capitalized(&said) }
    }

    fn thought_for(&self, ids: &[ItemId]) -> String {
        let texts = self.look.texts;
        self.time(ids).map_or_else(|| texts.thought.to_owned(), |it| texts.thought_for.replace("{}", &it))
    }

    /// What one step is called and what it was about.
    fn said(&self, id: ItemId) -> Said<'_> {
        let texts = self.look.texts;
        let running = self.runs(id);
        let Some(Item { kind, .. }) = self.chat.item(id) else { return Said::default() };
        match kind {
            ItemKind::Thinking { text, .. } if running => Said {
                title: texts.thinking,
                detail: heading(text).unwrap_or_default().to_owned(),
                code: false,
            },
            ItemKind::Thinking { .. } => Said { title: "", detail: self.thought_for(&[id]), code: false },
            ItemKind::Tool(tool) => {
                let title = match tool.class {
                    _ if tool.state == ToolState::Cancelled => texts.cancelled,
                    ToolClass::Read if running => texts.reading,
                    ToolClass::Read => texts.did_read,
                    ToolClass::Search if running => texts.searching,
                    ToolClass::Search => texts.did_search,
                    ToolClass::Edit if running => texts.changing,
                    ToolClass::Edit => texts.did_edit,
                    ToolClass::Command if running => texts.running,
                    ToolClass::Command => texts.did_run,
                    ToolClass::Todo => texts.todo,
                    ToolClass::Web => texts.web,
                    _ => &tool.name,
                };
                Said { title, detail: tool.title.clone(), code: tool.class == ToolClass::Command }
            }
            _ => Said::default(),
        }
    }

    /// One thought or one tool. `listed` says that it stands among others, which it is told apart from by its sign.
    fn step(&self, state: &S, id: ItemId, listed: bool) -> El {
        let Some(Item { kind, .. }) = self.chat.item(id) else { return col() };
        let said = self.said(id);
        let running = self.runs(id);
        let key = format!("step-{id}");
        let tool = self.tool(id);
        let failed = tool.is_some_and(|it| it.state == ToolState::Failed);
        let readable = match (kind, tool) {
            (ItemKind::Thinking { text, .. }, _) => !text.trim().is_empty(),
            (_, Some(tool)) if tool.diff.is_some() => true,
            (_, Some(tool)) if tool.class == ToolClass::Command => !running || !tool.output.trim().is_empty(),
            (_, Some(tool)) => !tool.output.trim().is_empty(),
            _ => false,
        };
        let open = readable && self.chat.is_open(&key, false);
        let sign = tool.map_or(&icons::BRAIN, |it| glyph(it.class));
        let head = Step {
            glyph: listed.then_some(sign),
            title: said.title,
            detail: &said.detail,
            code: said.code,
            running,
            failed,
            time: tool.and_then(|_| self.time(&[id])),
            open: readable.then_some(open),
        };
        let body = open.then(|| match (kind, tool) {
            (ItemKind::Thinking { text, done }, _) => self.thought(id, text, *done),
            (_, Some(tool)) if tool.diff.is_some() => self.change(state, id, tool),
            (_, Some(tool)) => self.output(id, tool),
            _ => col(),
        });
        self.opening(head, key, false, body, if listed { size::ICON + 7.0 } else { 0.0 })
    }

    /// Quieter than an answer, and behind a line.
    fn thought(&self, id: ItemId, text: &str, done: bool) -> El {
        let theme = &self.look.theme;
        let style = theme.markdown().text(theme.muted);
        let said = self.markdown(id, text, !done).style(style).build(&theme.kit);
        let line = el().key("line").absolute(0.0, 0.0).w(2.0).h_full().radius(1.0).fill(theme.line);
        col().w_full().pl(14.0).child(line).child(said)
    }

    fn titles(&self, tools: &[&Tool]) -> El {
        let theme = &self.look.theme;
        col().children(tools.iter().map(|tool| {
            let file = match tool.class {
                ToolClass::Read | ToolClass::Edit => inside(&tool.title),
                _ => None,
            };
            let title = text(tool.title.clone()).font(font::UI).color(theme.muted).truncate().shrink();
            let title = match file {
                Some(path) => self.opens(title, path),
                None => title.selectable(true),
            };
            row()
                .key(tool.call.clone())
                .w_full()
                .h(24.0)
                .gap(8.0)
                .center_y()
                .child(icon(glyph(tool.class), 14.0).color(theme.muted))
                .child(title)
        }))
    }

    /// The name of a file that leads to it.
    fn opens(&self, name: El, path: &str) -> El {
        let (follow, place) = (self.access.follow, Place { path: path.to_owned(), line: None });
        name.hover_group()
            .group_color(self.look.theme.text)
            .key("open-file")
            .role("button")
            .label(format!("{}: {path}", self.look.texts.open_file))
            .help(self.look.texts.open_file)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .on_press(move |state: &mut S, tx: &mut Tx| follow(state, Link::File(place.clone()), tx))
    }

    /// What a tool gave back. A command stands above that as a whole, because its line may have cut it off.
    fn output(&self, id: ItemId, tool: &Tool) -> El {
        let (theme, texts) = (&self.look.theme, self.look.texts);
        let shown = end_of(tool.output.trim_end(), SHOWN_OUTPUT);
        let running = tool.state == ToolState::Running;
        let shown = if shown.is_empty() && !running { texts.no_output } else { shown };
        let code = |said: &str, color| {
            text(said.to_owned()).font(font::CODE).color(color).wrap().wrap_anywhere().selectable(true)
        };
        let command = (tool.class == ToolClass::Command).then(|| {
            let failed = (tool.state == ToolState::Failed)
                .then(|| text(texts.status_failed).key("failed").font(font::SMALL).color(theme.error));
            row()
                .key("command")
                .w_full()
                .px(12.0)
                .py(8.0)
                .gap(8.0)
                .radius(size::CONTROL_RADIUS - 2.0)
                .fill(theme.card)
                .child(text("$").font(font::CODE).color(theme.muted).a11y_hidden())
                .child(code(&tool.title, theme.text).key("line").grow(1.0).shrink().min_w(0.0))
                .children(failed)
        });
        let said = (!shown.is_empty()).then(|| {
            col()
                .key("said")
                .w_full()
                .max_h(320.0)
                .scroll(ScrollSpec::stick_bottom())
                .child(col().w_full().px(12.0).py(8.0).child(code(shown, theme.muted)))
        });
        col()
            .key(format!("output-{id}"))
            .w_full()
            .padding(4.0)
            .radius(size::CONTROL_RADIUS)
            .fill(theme.panel)
            .children(command)
            .children(said)
    }

    /// What was changed in a file. A long change is cut off until asked for.
    fn change(&self, state: &S, id: ItemId, tool: &Tool) -> El {
        let (theme, texts) = (&self.look.theme, self.look.texts);
        let files = self.chat.diff(id).files();
        let (added, removed) =
            files.iter().fold((0, 0), |sum, it| (sum.0 + it.additions(), sum.1 + it.deletions()));
        let (read, write) = (self.access.read, self.access.write);
        let header = row()
            .children(file_name(self.look, &tool.title))
            .child(spacer())
            .children(counts(self.look, added, removed))
            .children(inside(&tool.title).map(|path| {
                let (follow, place) = (self.access.follow, Place { path: path.to_owned(), line: None });
                icon_button(self.look, &icons::EXTERNAL_LINK, texts.open_file)
                    .key("open-file")
                    .on_press(move |state: &mut S, tx: &mut Tx| follow(state, Link::File(place.clone()), tx))
            }));
        let diff = DiffView::new(
            move |state: &S| read(state).diff(id),
            move |state: &mut S| write(state).diff_mut(id),
        )
        .key(format!("diff-{id}"))
        .whole(true)
        .header_height(0.0)
        .look(theme.diff)
        .syntax_theme(theme.syntax)
        .build(state, &theme.kit);
        let long = tool.diff.as_ref().is_some_and(|it| it.lines().count() > LONG_CHANGE);
        if !long {
            return block(self.look, header, Some(diff));
        }
        let key = format!("whole-{id}");
        let whole = self.chat.is_open(&key, false);
        let diff = if whole {
            col().w_full().child(diff)
        } else {
            col().w_full().max_h(CUT_OFF).clip_rounded(0.0).child(diff)
        };
        let more = row()
            .key("more")
            .w_full()
            .h(size::ROW)
            .center()
            .fill(theme.panel)
            .hover(theme.raised)
            .cursor(Cursor::Pointer)
            .role("button")
            .focusable(true)
            .child(
                text(if whole { texts.show_less } else { texts.show_whole })
                    .font(font::SMALL_MEDIUM)
                    .color(theme.text),
            )
            .on_press(move |state: &mut S| write(state).toggle(&key, false));
        block(self.look, header, Some(col().w_full().child(diff.key("diff")).child(more)))
    }

    fn task(&self, id: ItemId, children: &[ItemId]) -> El {
        let Some(tool) = self.tool(id) else { return col() };
        let key = id.to_string();
        let readable = !children.is_empty() || !tool.output.trim().is_empty();
        let open = readable && self.chat.is_open(&key, false);
        let mut detail = tool.title.clone();
        if !children.is_empty() {
            detail = format!("{detail} · {}", (self.look.texts.steps)(children.len()));
        }
        let head = Step {
            glyph: None,
            title: self.look.texts.task,
            detail: &detail,
            code: false,
            running: tool.state == ToolState::Running,
            failed: tool.state == ToolState::Failed,
            time: self.time(&[id]),
            open: readable.then_some(open),
        };
        let body = open.then(|| {
            let tools: Vec<_> = children.iter().filter_map(|id| self.tool(*id)).collect();
            let answer = (!tool.output.trim().is_empty()).then(|| {
                let style = self.look.theme.markdown().body_font(font::UI).text(self.look.theme.muted);
                self.markdown(id, &tool.output, false).style(style).build(&self.look.theme.kit)
            });
            col().gap(8.0).child(self.titles(&tools)).children(answer)
        });
        self.opening(head, key, false, body, 14.0)
    }

    fn notice(&self, id: ItemId) -> El {
        let Some(Item { kind: ItemKind::Notice { text }, .. }) = self.chat.item(id) else { return col() };
        self.line(None, text, false)
    }

    fn working(&self) -> El {
        row().h(size::STEP).center_y().child(shimmer(self.look, self.look.texts.thinking, font::CHAT))
    }

    fn worked(&self, key: String, turn: TurnId) -> El {
        let texts = self.look.texts;
        let turns = self.chat.conversation.iter().flat_map(|it| &it.1.turns);
        let took =
            turns.filter(|it| it.id == turn).find_map(|it| duration(it.ended?.saturating_sub(it.started)));
        let title = took.map_or_else(|| texts.worked.to_owned(), |it| texts.worked_for.replace("{}", &it));
        let open = self.chat.is_open(&key, false);
        let (theme, write) = (&self.look.theme, self.access.write);
        let chevron = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
        row()
            .w_full()
            .h(size::STEP)
            .gap(6.0)
            .center_y()
            .hover_group()
            .role("button")
            .label(title.clone())
            .expanded(open)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .child(text(title).font(font::CHAT).color(theme.muted).group_color(theme.text))
            .child(icon(chevron, 14.0).color(theme.muted).a11y_hidden())
            .on_press(move |state: &mut S| write(state).toggle(&key, false))
    }

    fn ended(&self, id: TurnId) -> El {
        let Some(turn) =
            self.chat.conversation.as_ref().and_then(|it| it.1.turns.iter().find(|it| it.id == id))
        else {
            return col();
        };
        let texts = self.look.texts;
        let (glyph, title, failed) = match turn.state {
            TurnState::Failed => (Some(&icons::ALERT_CIRCLE), texts.turn_failed, true),
            TurnState::Interrupted => (Some(&icons::ALERT_CIRCLE), texts.turn_interrupted, false),
            _ => (None, texts.turn_stopped, false),
        };
        match turn.error.as_deref() {
            Some(crucible_proto::SETUP_FAILED) => {
                let last = self.chat.conversation.as_ref().and_then(|it| it.1.turns.last());
                let is_last = last.is_some_and(|it| it.id == id);
                let retry = self.access.retry;
                let again =
                    button(self.look, texts.try_again, false, true, move |app: &mut S| retry(app, id, false));
                let without =
                    button(self.look, texts.go_on_without_setup, false, true, move |app: &mut S| {
                        retry(app, id, true)
                    });
                let ways = row().key("ways").w_full().flex_wrap().gap(8.0).pl(10.0).pb(4.0);
                col()
                    .w_full()
                    .child(self.line(glyph, texts.setup_failed, true))
                    .children(is_last.then(|| ways.child(again.key("again")).child(without.key("without"))))
            }
            Some(reason) if !reason.is_empty() => self.line(glyph, &format!("{title}: {reason}"), failed),
            _ => self.line(glyph, title, failed),
        }
    }

    fn line(&self, glyph: Option<&'static Icon>, said: &str, failed: bool) -> El {
        let theme = &self.look.theme;
        let color = if failed { theme.error } else { theme.muted };
        row()
            .w_full()
            .py(4.0)
            .gap(8.0)
            .children(glyph.map(|it| row().h(20.0).center_y().child(icon(it, size::ICON).color(color))))
            .child(
                text(said.to_owned())
                    .font(font::UI)
                    .color(color)
                    .wrap()
                    .wrap_anywhere()
                    .grow(1.0)
                    .shrink()
                    .selectable(true),
            )
    }

    /// A step with what it shows when open, as far in as its words.
    fn opening(&self, head: Step<'_>, key: String, usually: bool, body: Option<El>, inset: f32) -> El {
        let (write, opens) = (self.access.write, head.open.is_some());
        let head = head.build(self.look, move |state: &mut S| write(state).toggle(&key, usually)).key("head");
        let open = body.is_some();
        let body = body.map(|body| {
            row()
                .key("body")
                .w_full()
                .pt(2.0)
                .pb(8.0)
                .child(col().w_full().shrink().pl(inset).child(body.w_full()))
        });
        // It is there while closed as well, so that it can grow.
        let fold = opens.then(|| {
            col().key("fold").w_full().animated_height_auto(open, Spring::new(0.25, 0.0)).children(body)
        });
        col().child(head).children(fold)
    }

    /// How long these took together.
    fn time(&self, ids: &[ItemId]) -> Option<String> {
        let items = ids.iter().filter_map(|id| self.chat.item(*id));
        let spent = items.filter_map(|it| Some(it.ended.unwrap_or(self.now).saturating_sub(it.started?)));
        duration(spent.sum())
    }

    fn tool(&self, id: ItemId) -> Option<&Tool> {
        match &self.chat.item(id)?.kind {
            ItemKind::Tool(tool) => Some(tool),
            _ => None,
        }
    }
}

/// Two units at most, and nothing for less than a second.
/// How long something took, or `None` if that is not worth saying.
pub fn duration(time: Time) -> Option<String> {
    let seconds = time / 1000;
    let (minutes, hours) = (seconds / 60, seconds / 3600);
    let pair = |whole: u64, unit: &str, rest: u64, smaller: &str| match rest {
        0 => format!("{whole} {unit}"),
        _ => format!("{whole} {unit} {rest} {smaller}"),
    };
    match seconds {
        0 => None,
        1..60 => Some(format!("{seconds} s")),
        60..3600 => Some(pair(minutes, "min", seconds % 60, "s")),
        _ => Some(pair(hours, "h", minutes % 60, "min")),
    }
}

fn glyph(class: ToolClass) -> &'static Icon {
    match class {
        ToolClass::Read => &icons::FILE_TEXT,
        ToolClass::Search => &icons::SEARCH,
        ToolClass::Edit => &icons::PENCIL,
        ToolClass::Command => &icons::TERMINAL_2,
        ToolClass::Web => &icons::WORLD,
        ToolClass::Task | ToolClass::Todo => &icons::LIST_DETAILS,
        ToolClass::Other => &icons::TOOL,
    }
}

fn last_part(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

fn capitalized(said: &str) -> String {
    let mut letters = said.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

/// The last heading of some thoughts: a Markdown heading or a line that is bold as a whole.
pub(crate) fn heading(thoughts: &str) -> Option<&str> {
    thoughts.lines().rev().find_map(|line| {
        let line = line.trim();
        let heading = match line.strip_prefix('#') {
            Some(rest) => rest.trim_start_matches('#').strip_prefix(' ')?,
            None => line.strip_prefix("**")?.strip_suffix("**")?,
        };
        let heading = heading.trim();
        (!heading.is_empty() && !heading.contains("**")).then_some(heading)
    })
}

/// The last `limit` bytes of `text`, from a whole line on if there is one.
pub(crate) fn end_of(text: &str, limit: usize) -> &str {
    let Some(mut start) = text.len().checked_sub(limit) else { return text };
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let end = &text[start..];
    end.split_once('\n').map_or(end, |it| it.1)
}

/// A path in the folder of the thread. Others are not shown here.
pub(crate) fn inside(path: &str) -> Option<&str> {
    let elsewhere = path.is_empty() || path.starts_with(['/', '\\', '~']) || path.get(1..2) == Some(":");
    (!elsewhere).then_some(path)
}

/// Where a link of an agent leads.
fn mentioned(url: &str) -> Option<Link> {
    if is_web(url) { Some(Link::Web(url.into())) } else { Place::read(url).map(Link::File) }
}
