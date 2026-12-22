//! A plan the agent proposes before it begins, as a card at the end of the conversation.

use crucible_chat::prose;
use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::RequestId;
use crucible_theme::{font, icons, size};
use rune::{El, FileDialogOptions, Tx, col, row, spacer, text};
use rune_kit::{Menu, MenuItem, Placement};

use crate::app::App;
use crate::approval::decision;
use crate::reason::own;
use crate::view::CHAT;

pub mod save;

/// A plan with more than this is folded, and how high it is then.
const LETTERS: usize = 900;
const LINES: usize = 20;
const FOLDED: f32 = 416.0;

pub fn card(app: &App, look: &Look, id: RequestId, plan: &str) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (title, rest) = titled(plan);
    let badge = row()
        .key("badge")
        .h(18.0)
        .px(4.0)
        .center()
        .radius(4.0)
        .fill(t.secondary)
        .child(text(texts.plan_short).font(font::TINY).color(t.secondary_foreground));
    let title = text(title.unwrap_or(texts.plan).to_owned()).key("title").font(font::UI_MEDIUM);
    let head = row()
        .key("head")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(badge)
        .child(title.color(t.foreground).truncate().shrink())
        .child(spacer())
        .child(menu(app, look, id, plan, &mut Vec::new()));
    let words = prose(&app.chat, look, CHAT, &format!("plan-{id}"), rest).build(&look.theme.kit);
    let long = plan.len() > LETTERS || plan.lines().count() > LINES;
    let open = app.asks.unfolded.contains(&id);
    let mut words = col().key("plan").w_full().child(words);
    if long && !open {
        words = words.max_h(FOLDED).clip_rounded(0.0).mask_fade_y(0.0, 96.0);
    }
    let fold = long.then(|| {
        let says = if open { texts.collapse_plan } else { texts.expand_plan };
        let fold = Button::new(says).kind(Kind::Outline).size(Size::Sm).build(look, move |app: &mut App| {
            let all = &mut app.asks.unfolded;
            match all.iter().position(|it| *it == id) {
                Some(place) => drop(all.remove(place)),
                None => all.push(id),
            }
        });
        row().key("fold").w_full().justify_center().child(fold.key("unfold").expanded(open))
    });
    let card = col()
        .key(format!("request-{id}"))
        .role("group")
        .label(texts.plan)
        .w_full()
        .gap(16.0)
        .padding(20.0)
        .radius(size::MESSAGE_RADIUS)
        .fill(t.card.alpha(t.card.a * 0.7))
        .border(1.0, t.border.alpha(t.border.a * 0.8))
        .child(head)
        .child(words)
        .children(fold)
        .child(decision(app, look, id, [texts.reject_plan, texts.accept_plan]));
    row().key(format!("plan-{id}")).w_full().px(4.0).child(card)
}

/// The heading a plan begins with, and what comes after it.
fn titled(plan: &str) -> (Option<&str>, &str) {
    let plan = plan.trim();
    let (first, rest) = plan.split_once('\n').unwrap_or((plan, ""));
    let title = first.trim_start_matches('#');
    let is_title = title.len() < first.len() && title.starts_with(' ') && !title.trim().is_empty();
    if is_title { (Some(title.trim()), rest.trim_start()) } else { (None, plan) }
}

/// What the plan is good for besides being decided on.
pub fn menu(app: &App, look: &Look, id: RequestId, plan: &str, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let trigger = Button::sign(&icons::DOTS, texts.plan_actions).kind(Kind::Outline).size(Size::Xs);
    let (copied, saved) = (plan.to_owned(), plan.to_owned());
    let copy = move |_: &mut App, tx: &mut Tx| tx.copy(copied.clone());
    Menu::new(format!("plan-actions-{id}"))
        .label(texts.plan_actions)
        .trigger(trigger.face(look))
        .placement(Placement::BottomEnd)
        .open_state(app.asks.menu(id), move |app: &mut App| app.asks.menu_mut(id))
        .item(MenuItem::new(texts.copy_plan).key("copy").on_select_tx(copy))
        .item(MenuItem::new(texts.download_plan).key("download").on_select_tx(move |_: &mut App, tx| {
            download(saved.clone(), tx);
        }))
        .item(MenuItem::new(texts.save_plan_here).key("save").on_select(move |app: &mut App| {
            app.ask_where_to_save(id);
        }))
        .build(&look.theme.kit, layer)
}

/// What its file is called, after its heading.
fn file_name(plan: &str) -> String {
    let name = titled(plan).0.unwrap_or_default().to_lowercase();
    let words: Vec<_> = name.split(|it: char| !it.is_alphanumeric()).filter(|it| !it.is_empty()).collect();
    if words.is_empty() { "plan.md".into() } else { words.join("-") + ".md" }
}

fn download(plan: String, tx: &mut Tx) {
    let options =
        FileDialogOptions { file_name: Some(file_name(&plan)), ..FileDialogOptions::default() };
    tx.save_file(options, move |app: &mut App, chosen, _| {
        let written = match chosen {
            Ok(Some(path)) => std::fs::write(path, plan),
            Ok(None) => Ok(()),
            Err(error) => return app.problem = Some(own(&error)),
        };
        app.problem = written.err().map(|it| own(&it)).or(app.problem.take());
    });
}

#[cfg(test)]
mod tests {
    use super::{file_name, titled};

    #[test]
    fn a_plan_is_named_after_its_heading() {
        assert_eq!(titled("# Cache results\n\nFirst"), (Some("Cache results"), "First"));
        assert_eq!(titled("First\n# Later"), (None, "First\n# Later"));
        assert_eq!(titled("#tag"), (None, "#tag"));
        assert_eq!(file_name("# Cache: search results\n\nFirst"), "cache-search-results.md");
        assert_eq!((file_name("First").as_str(), file_name("# ?").as_str()), ("plan.md", "plan.md"));
    }
}
