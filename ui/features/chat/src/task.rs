//! A subagent: what it was asked, what it did and what it came back with.

use crucible_kit::{Button, Dots, Kind, Size, Step};
use crucible_proto::{ItemId, ItemKind, ToolState};
use crucible_theme::{font, size};
use rune::{El, Tx, col, row, text};

use crate::progress::came_back;
use crate::steps::dots;
use crate::view::Rows;

impl<S: 'static> Rows<'_, S> {
    pub(crate) fn task(&self, id: ItemId, children: &[ItemId]) -> El {
        let Some(tool) = self.tool_of(id) else { return col() };
        let (key, access) = (id.to_string(), self.access);
        let answer = came_back(tool);
        let readable = !children.is_empty() || !answer.is_empty();
        let open = readable && self.chat.is_open(&key, false);
        let runs = |it: &ItemId| self.tool_of(*it).is_some_and(|it| it.state == ToolState::Running);
        let head = Step {
            does: Dots::Wait,
            words: if tool.title.is_empty() { &tool.name } else { &tool.title },
            running: tool.state == ToolState::Running || children.iter().any(runs),
            failed: tool.state == ToolState::Failed,
            when: self.at(id),
            bright: false,
            inner: false,
            open: readable.then_some(open),
        };
        let body = open.then(|| {
            let steps = children.iter().filter_map(|it| self.child(*it));
            let answer = (!answer.is_empty()).then(|| {
                let style = self.look.theme.markdown().text(self.look.theme.muted);
                self.prose(&id.to_string(), answer, false, style).build(&self.look.theme.kit)
            });
            let open = Button::new(self.look.texts.open_subagent).kind(Kind::Outline).size(Size::Xs);
            let open = open.build(self.look, move |s: &mut S, tx: &mut Tx| (access.open_agent)(s, id, tx));
            let steps = col().key("steps").w_full().children(steps);
            col().gap(8.0).child(steps).children(answer).child(row().child(open.key("open")))
        });
        self.opening(head, key, body, 26.0)
    }

    /// One thing it did. Where that was about a file, it leads there.
    fn child(&self, id: ItemId) -> Option<El> {
        let theme = &self.look.theme;
        if let ItemKind::Said { text, .. } = &self.chat.item(id)?.kind {
            let style = theme.markdown().text(theme.muted);
            let said = self.prose(&id.to_string(), text, false, style).build(&theme.kit);
            return Some(col().key(id.to_string()).w_full().py(4.0).child(said));
        }
        let tool = self.tool_of(id)?;
        let words = text(self.label(id)).key("words").font(font::CHAT).color(theme.muted).truncate().shrink();
        let line = row().key(id.to_string()).w_full().h(size::STEP - 4.0).gap(8.0).center_y();
        let line = line.child(dots(tool.class).still(14.0, theme.muted));
        Some(match self.file_of(tool) {
            Some(path) => self.leads(line.child(words.group_color(theme.text)), path),
            None => line.child(words),
        })
    }
}
