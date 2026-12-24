//! Dictation: with which microphone, in which language, and what is installed for it.

use crucible_kit::{Button, Kind, Look, Size, meter};
use crucible_theme::font;
use crucible_voice::catalog::LANGUAGES;
use rune::{El, row, text};

use super::diffs::FIELD;
use super::lines::Pick;
use super::{group, line, setting};
use crate::app::App;
use crate::storage::bytes;
use crate::voice::{Failure, Stage, why};

/// What the model is called by those who made it.
const MODEL: &str = "Cohere Transcribe 2";

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    if !app.voice.there() {
        let none = line(look, texts.voice_input, Some(texts.voice_not_here)).key("none");
        return vec![group(look, "voice", None, vec![none])];
    }
    let on = setting(
        look,
        "voice-on",
        texts.voice_input,
        Some(texts.voice_input_detail),
        &[texts.off, texts.on],
        (Some(app.voice.wanted.on.into()), Some(1)),
        |app, at, _| app.turn_voice(at == 1),
    );
    let rows = vec![on, microphone(app, look, layer), language(app, look, layer)];
    vec![
        group(look, "voice", None, rows),
        group(look, "voice-model", Some(texts.voice_installed), vec![model(app, look)]),
    ]
}

fn microphone(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (texts, seen) = (look.texts, &app.voice.seen);
    // Names of microphones are long, so the one of the system stands below.
    let usual = seen.usual.as_ref().map(|it| format!("{}: {it}", texts.system_default));
    let there = names(app);
    let choices: Vec<&str> =
        std::iter::once(texts.system_default).chain(there.iter().map(String::as_str)).collect();
    let wanted = app.voice.wanted.microphone.as_ref();
    let pick = Pick {
        key: "voice-microphone",
        name: texts.voice_microphone,
        detail: usual.as_deref(),
        choices: &choices,
        chosen: Some(wanted.and_then(|it| there.iter().position(|name| name == it)).map_or(0, |it| it + 1)),
        usual: 0,
        wide: FIELD,
        picture: None,
    };
    pick.build(app, look, layer, |app, at, _| {
        app.voice.wanted.microphone = at.checked_sub(1).and_then(|it| names(app).into_iter().nth(it));
    })
}

/// The microphones there are, and the chosen one also when it is not plugged in.
fn names(app: &App) -> Vec<String> {
    let mut names = app.voice.seen.microphones.clone();
    names.extend(app.voice.wanted.microphone.clone().filter(|it| !app.voice.seen.microphones.contains(it)));
    names
}

fn language(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let choices: Vec<&str> =
        std::iter::once(texts.voice_any_language).chain(LANGUAGES.iter().map(|it| it.1)).collect();
    let wanted = app.voice.wanted.language.as_deref();
    let at = wanted.and_then(|it| LANGUAGES.iter().position(|language| language.0 == it));
    let pick = Pick {
        key: "voice-language",
        name: texts.voice_language,
        detail: Some(texts.voice_language_detail),
        choices: &choices,
        chosen: Some(at.map_or(0, |it| it + 1)),
        usual: 0,
        wide: FIELD,
        picture: None,
    };
    pick.build(app, look, layer, |app, at, _| {
        let language = at.checked_sub(1).and_then(|it| LANGUAGES.get(it));
        app.voice.wanted.language = language.map(|it| it.0.to_owned());
    })
}

/// What is installed, and what can be done about it.
fn model(app: &App, look: &Look) -> El {
    let (t, texts, voice) = (&look.theme.t, look.texts, &app.voice);
    let whole = bytes(voice.bytes(), texts);
    let there = bytes(voice.seen.bytes, texts);
    let (detail, act) = match voice.stage {
        Stage::Loading { done, total } => {
            let part = done as f32 / total.max(1) as f32;
            let said = text(format!("{}{}", (part * 100.0) as u32, texts.percent));
            let said = said.key("part").font(font::even(font::SMALL)).color(t.muted_foreground);
            let act = row().key("act").gap(10.0).center_y().child(said);
            let act = act.child(row().key("meter").w(96.0).child(meter(look, part, t.primary)));
            let cancel = small(texts.cancel).build(look, App::leave_voice).key("cancel");
            (texts.voice_loads.replacen("{}", &whole, 1), act.child(cancel))
        }
        Stage::Checking => {
            let cancel = small(texts.cancel).build(look, App::leave_voice).key("cancel");
            (texts.voice_checking.to_owned(), row().key("act").child(cancel))
        }
        _ if voice.seen.installed => {
            let remove = small(texts.remove).build(look, App::remove_voice).key("remove");
            (texts.voice_there.replacen("{}", &there, 1), row().key("act").child(remove))
        }
        _ => {
            // Half a download is kept, and goes on where it was.
            let half = voice.seen.bytes >= 1_000_000;
            let failed = match voice.stage {
                Stage::Failed(Failure::Download(hitch)) => Some(why(hitch, look)),
                _ => None,
            };
            let detail = if half { texts.voice_half } else { texts.voice_missing };
            let detail = detail.replacen("{size}", &whole, 1).replacen("{part}", &there, 1);
            let detail = failed.unwrap_or(detail);
            let remove = half.then(|| small(texts.remove).build(look, App::remove_voice).key("remove"));
            let load = small(texts.download_file).build(look, App::load_voice).key("load");
            (detail, row().key("act").gap(8.0).children(remove).child(load))
        }
    };
    line(look, MODEL, Some(&detail)).key("voice-files").child(act)
}

fn small(says: &str) -> Button<'_> {
    Button::new(says).kind(Kind::Outline).size(Size::Sm)
}
