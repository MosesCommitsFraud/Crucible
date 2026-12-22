//! How messages are sent, and what of the conversation is shown and read out.

use crucible_chat::Calls;
use crucible_kit::Look;
use rune::El;

use super::diffs::FIELD;
use super::lines::Pick;
use super::looks::fold::fold;
use super::{Settings, group, setting};
use crate::aloud::Aloud;
use crate::app::App;
use crate::aside::Beside;
use crate::sending::{Follows, Sends};

const SENDS: [Sends; 3] = [Sends::Enter, Sends::EnterInOneLine, Sends::WithControl];
const FOLLOWS: [Follows; 2] = [Follows::Queue, Follows::Steer];
const BESIDE: [Beside; 2] = [Beside::Panel, Beside::Main];
const CALLS: [Calls; 4] = [Calls::All, Calls::Failed, Calls::None, Calls::Zen];
const ALOUD: [Aloud; 3] = [Aloud::Status, Aloud::Messages, Aloud::Everything];

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (texts, now, usual) = (look.texts, app.settings, Settings::default());
    let control = if cfg!(target_os = "macos") { "⌘" } else { texts.key_ctrl };
    let named = |form: &str| form.replace("{}", control);
    let (in_one, always) = (named(texts.send_with_lines), named(texts.send_always));
    let rich = setting(
        look,
        "rich-text",
        texts.rich_text,
        Some(texts.rich_text_detail),
        &[texts.off, texts.on],
        (Some(now.rich_text.into()), Some(usual.rich_text.into())),
        |app, at, _| app.settings.rich_text = at == 1,
    );
    let sends = Pick {
        key: "sends",
        name: texts.send_shortcut,
        detail: Some(texts.send_shortcut_detail),
        choices: &[texts.key_enter, &in_one, &always],
        chosen: Some(now.sends as usize),
        usual: usual.sends as usize,
        wide: FIELD,
        picture: None,
    };
    let sends =
        sends.build(app, look, layer, |app, at, _| app.settings.sends = SENDS[at.min(SENDS.len() - 1)]);
    let skills = setting(
        look,
        "skills",
        texts.skills_in_slash,
        Some(texts.skills_in_slash_detail),
        &[texts.off, texts.on],
        (Some(now.skills_in_slash.into()), Some(usual.skills_in_slash.into())),
        |app, at, _| app.settings.skills_in_slash = at == 1,
    );
    let images = setting(
        look,
        "images",
        texts.fits_images,
        Some(texts.fits_images_detail),
        &[texts.off, texts.on],
        (Some(now.fits_images.into()), Some(usual.fits_images.into())),
        |app, at, _| app.settings.fits_images = at == 1,
    );
    let mine = setting(
        look,
        "at-mine",
        texts.opens_at_mine,
        Some(texts.opens_at_mine_detail),
        &[texts.off, texts.on],
        (Some(now.opens_at_mine.into()), Some(usual.opens_at_mine.into())),
        |app, at, _| app.settings.opens_at_mine = at == 1,
    );
    let more = fold(app, look, vec![skills], |it| &mut it.composer);
    let opposite = named(match now.sends {
        Sends::Enter => texts.follow_opposite,
        Sends::EnterInOneLine => texts.follow_opposite_lines,
        Sends::WithControl => texts.follow_opposite_shift,
    });
    let detail = format!("{} {opposite}", texts.follow_ups_detail);
    let follows = Pick {
        key: "follows",
        name: texts.follow_up,
        detail: Some(&detail),
        choices: &[texts.follow_queue, texts.follow_steer],
        chosen: Some(now.follows as usize),
        usual: usual.follows as usize,
        wide: FIELD,
        picture: None,
    };
    let follows = follows
        .build(app, look, layer, |app, at, _| app.settings.follows = FOLLOWS[at.min(FOLLOWS.len() - 1)]);
    let detail = named(match now.beside {
        Beside::Panel => texts.beside_panel_detail,
        Beside::Main => texts.beside_main_detail,
    });
    let beside = Pick {
        key: "opens",
        name: texts.beside_in,
        detail: Some(&detail),
        choices: &[texts.beside_panel, texts.beside_main],
        chosen: Some(now.beside as usize),
        usual: usual.beside as usize,
        wide: FIELD,
        picture: None,
    };
    let beside =
        beside.build(app, look, layer, |app, at, _| app.settings.beside = BESIDE[at.min(BESIDE.len() - 1)]);
    let calls = Pick {
        key: "calls",
        name: texts.tool_calls,
        detail: Some(texts.tool_calls_detail),
        choices: &[texts.calls_all, texts.calls_failed, texts.calls_none, texts.calls_zen],
        chosen: CALLS.iter().position(|it| *it == now.calls),
        usual: 0,
        wide: FIELD,
        picture: None,
    };
    let calls = calls.build(app, look, layer, |app, at, _| {
        app.settings.calls = CALLS[at.min(CALLS.len() - 1)];
        app.chat.show_calls(app.settings.calls);
    });
    let aloud = Pick {
        key: "aloud",
        name: texts.announcements,
        detail: Some(texts.announcements_detail),
        choices: &[texts.aloud_status, texts.aloud_messages, texts.aloud_everything],
        chosen: Some(now.aloud as usize),
        usual: usual.aloud as usize,
        wide: 192.0,
        picture: None,
    };
    let aloud =
        aloud.build(app, look, layer, |app, at, _| app.settings.aloud = ALOUD[at.min(ALOUD.len() - 1)]);
    let title = setting(
        look,
        "title-says",
        texts.title_says,
        Some(texts.title_says_detail),
        &[texts.off, texts.on],
        (Some(now.title_says.into()), Some(usual.title_says.into())),
        |app, at, _| app.settings.title_says = at == 1,
    );
    vec![
        group(look, "composer", Some(texts.composer), vec![rich, sends, images, more]),
        group(look, "follow-ups", Some(texts.follow_ups), vec![follows]),
        group(look, "beside", Some(texts.beside), vec![beside]),
        group(look, "opening", Some(texts.opening_threads), vec![mine]),
        group(look, "activity", Some(texts.activity), vec![calls]),
        group(look, "screen-reader", Some(texts.screen_reader), vec![aloud, title]),
    ]
}
