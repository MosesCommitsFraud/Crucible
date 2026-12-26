//! The graphics cards of this computer, and the programs that run models on them.

use crucible_kit::{Look, Sunk, button, icon_button, working};
use crucible_proto::ModelAct;
use crucible_theme::{font, icons};
use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Switch, TextInput};

use crate::app::App;
use crate::reason;
use crate::settings::{group, led, line};

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    if let Some(model) = &app.machine.deleting {
        crate::confirm::Confirm {
            key: "delete-model",
            title: &format!("{}: {model}", texts.model_delete),
            why: texts.model_delete_why,
            lines: Vec::new(),
            cancel: (texts.cancel, |app: &mut App| app.machine.deleting = None),
            act: Some((texts.delete, App::delete_model)),
            harmless: false,
        }
        .show(look, layer);
    }
    groups(app, look)
}

/// Graphics cards and who uses them, and the programs for local models with their models.
fn groups(app: &App, look: &Look) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let small = |it: String| text(it).font(font::SMALL).color(theme.muted);
    let known = match &app.machine.local {
        None => return Vec::new(),
        Some(Err(failure)) => {
            return vec![group(
                look,
                "local",
                Some(texts.local_models),
                vec![line(look, &reason::said(failure, texts), None)],
            )];
        }
        Some(Ok(known)) => known,
    };
    let gb = |mib: u64| format!("{:.1}", mib as f64 / 1024.0);
    let mut cards: Vec<El> = known
        .gpus
        .iter()
        .enumerate()
        .map(|(at, it)| {
            let memory = texts.gpu_memory.replacen("{}", &gb(it.used), 1).replacen("{}", &gb(it.total), 1);
            let busy = it.busy.map(|busy| texts.gpu_busy.replacen("{}", &busy.to_string(), 1));
            let sign = icon(&icons::CHIP, 18.0).key("sign").color(theme.muted).a11y_hidden();
            led(sign, line(look, &it.name, Some(&memory)).children(busy.map(|it| small(it).key("busy"))))
                .key(format!("gpu-{at}"))
        })
        .collect();
    cards.extend(known.consumers.iter().map(|it| {
        let below = el().key("none").size(18.0, 18.0);
        let detail = texts.gpu_consumer_detail.replacen("{}", &it.pid.to_string(), 1);
        let used = it.used.map(|used| small(format!("{} GB", gb(used))).key("used"));
        led(below, line(look, &it.name, Some(&detail)).children(used)).key(format!("consumer-{}", it.pid))
    }));
    if cards.is_empty() {
        cards.push(line(look, texts.no_graphics_card, None).key("none"));
    }
    let mut models = Vec::new();
    let installed = |name: &str, detail: &str, version: Option<&str>, key: &str| {
        let version = match version {
            Some(version) => small(version.to_owned()).key("version"),
            None => text(texts.not_installed).key("missing").font(font::SMALL).color(theme.attention),
        };
        line(look, name, Some(detail)).child(version).key(key.to_owned())
    };
    match &known.ollama {
        Some(ollama) => {
            let version = ollama.version.as_deref().unwrap_or("");
            models.push(installed("Ollama", texts.ollama_detail, Some(version), "ollama"));
            match &ollama.models {
                Ok(listed) if listed.is_empty() => {
                    models.push(line(look, texts.no_models, None).key("no-models"))
                }
                Ok(listed) => models.extend(listed.iter().enumerate().map(|(at, it)| {
                    let below = el().key("none").size(18.0, 18.0);
                    let loaded = it.loaded.as_ref().map(|it| {
                        text(format!("{} · {it}", texts.model_loaded))
                            .key("loaded")
                            .font(font::SMALL)
                            .color(theme.accent)
                    });
                    let busy = app.machine.acting.as_deref() == Some(it.name.as_str());
                    let free = app.machine.acting.is_none();
                    let (name, act) = (
                        it.name.clone(),
                        if it.loaded.is_some() { ModelAct::Unload } else { ModelAct::Load },
                    );
                    let label = if act == ModelAct::Load { texts.model_load } else { texts.model_unload };
                    let toggle =
                        button(look, label, false, free, move |app: &mut App| app.act_on_model(&name, act))
                            .key("toggle");
                    let name = it.name.clone();
                    let delete = icon_button(look, &icons::TRASH, texts.model_delete)
                        .key("delete")
                        .on_press(move |app: &mut App, _: &mut Tx| app.machine.deleting = Some(name.clone()));
                    let controls = if busy {
                        vec![working(look, theme.muted).key("busy")]
                    } else {
                        vec![toggle, delete]
                    };
                    led(below, line(look, &it.name, Some(&it.size)).children(loaded).children(controls))
                        .key(format!("model-{at}"))
                })),
                Err(said) => models.push(line(look, said, None).key("failed")),
            }
            // A name that is not listed yet is being downloaded.
            let listed =
                ollama.models.as_ref().map(|it| it.iter().map(|it| it.name.as_str()).collect::<Vec<_>>());
            let pulling = app
                .machine
                .acting
                .as_deref()
                .filter(|it| *it != "llama-server")
                .filter(|it| listed.as_ref().is_ok_and(|listed| !listed.contains(it)));
            let field = TextInput::new(&app.machine.pull)
                .label(texts.model_pull)
                .placeholder("qwen2.5-coder:7b")
                .width(Some(200.0))
                .on_edit(|app: &mut App| &mut app.machine.pull)
                .on_submit(|app: &mut App, _| app.pull_model())
                .build(&theme.kit)
                .sunk_line(look)
                .key("name");
            let ready = !app.machine.pull.text.trim().is_empty()
                && app.machine.acting.is_none()
                && known.pulling.is_none();
            let pull = button(look, texts.model_pull_now, false, ready, App::pull_model).key("pull");
            let controls = match (known.pulling.as_deref(), pulling) {
                (Some(going), _) => {
                    let part =
                        if going.total > 0 { going.completed as f32 / going.total as f32 } else { 0.0 };
                    let said = if going.total > 0 {
                        format!("{} · {} %", going.status, (part * 100.0).round())
                    } else {
                        going.status.clone()
                    };
                    row()
                        .key("controls")
                        .gap(8.0)
                        .center_y()
                        .child(
                            rune::col()
                                .key("progress")
                                .w(220.0)
                                .gap(4.0)
                                .child(small(format!("{} · {said}", going.model)).key("pulling").truncate())
                                .child(crucible_kit::meter(look, part, theme.accent).key("bar")),
                        )
                        .child(working(look, theme.muted).key("busy"))
                }
                (None, Some(name)) => row()
                    .key("controls")
                    .gap(8.0)
                    .center_y()
                    .child(small(name.to_owned()).key("pulling"))
                    .child(working(look, theme.muted).key("busy")),
                (None, None) => row().key("controls").gap(8.0).center_y().child(field).child(pull),
            };
            models.push(
                line(look, texts.model_pull, Some(texts.model_pull_detail)).key("pull").child(controls),
            );
        }
        None => models.push(installed("Ollama", texts.ollama_detail, None, "ollama")),
    }
    if let Some(failure) = &app.machine.model_failed {
        let said = reason::said(failure, texts);
        models.push(
            text(said).key("model-failed").font(font::SMALL).color(theme.attention).wrap().px(14.0).py(10.0),
        );
    }
    models.push(installed(
        "llama-server",
        texts.llama_server_detail,
        known.llama_server.as_deref(),
        "llama-server",
    ));
    if known.llama_server.is_some() {
        models.extend(llama(app, known.llama_running.as_deref(), look));
    }
    vec![
        group(look, "gpus", Some(texts.graphics_cards), cards),
        group(look, "local", Some(texts.local_models), models),
    ]
}

/// How many layers of the model go to the graphics card: all of them first, none last.
pub const LAYERS: [u32; 5] = [999, 32, 16, 8, 0];

/// After how many minutes without a request llama-server stops; the first is never.
pub const IDLE: [Option<u32>; 4] = [None, Some(15), Some(30), Some(60)];

/// What llama-server gets to choose from as its context.
pub const CONTEXTS: [u32; 4] = [4096, 8192, 16384, 32768];

/// The model llama-server runs and what it wrote last, or how to start one.
fn llama(app: &App, running: Option<&crucible_proto::LlamaRunning>, look: &Look) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let busy = app.machine.acting.as_deref() == Some("llama-server");
    let free = app.machine.acting.is_none();
    let mut rows = Vec::new();
    if let Some(running) = running {
        let name = std::path::Path::new(&running.start.model)
            .file_name()
            .map_or_else(|| running.start.model.clone(), |it| it.to_string_lossy().into_owned());
        let detail = match &running.ended {
            Some(how) => format!("{} · {how}", texts.llama_ended),
            None => format!(
                "{} {} · {} {}",
                texts.llama_runs, running.start.port, running.start.context, texts.llama_context
            ),
        };
        let stop = (running.ended.is_none()).then(|| {
            if busy {
                working(look, theme.muted).key("busy")
            } else {
                button(look, texts.llama_stop, false, free, |app: &mut App| app.llama(false)).key("stop")
            }
        });
        rows.push(line(look, &name, Some(&detail)).key("llama-running").children(stop));
        let log: Vec<El> = running
            .log
            .iter()
            .rev()
            .take(8)
            .rev()
            .enumerate()
            .map(|(at, it)| {
                text(it.clone()).key(format!("log-{at}")).font(font::CODE).color(theme.muted).truncate()
            })
            .collect();
        if !log.is_empty() {
            rows.push(col().children(log).key("llama-log").px(14.0).py(8.0));
        }
        if running.ended.is_none() {
            return rows;
        }
    }
    let field = TextInput::new(&app.machine.llama_model)
        .label(texts.llama_start)
        .placeholder("C:\\models\\qwen2.5-coder-7b.gguf")
        .width(Some(260.0))
        .on_edit(|app: &mut App| &mut app.machine.llama_model)
        .on_submit(|app: &mut App, _| app.llama(true))
        .build(&theme.kit)
        .sunk_line(look)
        .key("model");
    let ready = free && !app.machine.llama_model.text.trim().is_empty();
    let start = if busy {
        working(look, theme.muted).key("busy")
    } else {
        button(look, texts.llama_start_now, false, ready, |app: &mut App| app.llama(true)).key("start")
    };
    let controls = row().key("controls").gap(8.0).center_y().child(field).child(start);
    rows.push(
        line(look, texts.llama_start, Some(texts.llama_start_detail)).key("llama-start").child(controls),
    );
    let names: Vec<String> = CONTEXTS.iter().map(|it| format!("{}k", it / 1024)).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    rows.push(crate::settings::setting(
        look,
        "llama-context",
        texts.llama_context,
        Some(texts.llama_context_detail),
        &names,
        (Some(app.machine.llama_context), Some(0)),
        |app: &mut App, at, _: &mut Tx| app.machine.llama_context = at,
    ));
    let names: Vec<String> =
        IDLE.iter().map(|it| it.map_or_else(|| texts.never.to_owned(), |it| format!("{it} min"))).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    rows.push(crate::settings::setting(
        look,
        "llama-idle",
        texts.llama_idle,
        Some(texts.llama_idle_detail),
        &names,
        (Some(app.machine.llama_idle), Some(0)),
        |app: &mut App, at, _: &mut Tx| app.machine.llama_idle = at,
    ));
    let names: Vec<String> = LAYERS
        .iter()
        .map(|it| match it {
            999 => texts.all_layers.to_owned(),
            0 => texts.no_layers.to_owned(),
            it => it.to_string(),
        })
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    rows.push(crate::settings::setting(
        look,
        "llama-gpu",
        texts.llama_gpu,
        Some(texts.llama_gpu_detail),
        &names,
        (Some(app.machine.llama_layers), Some(0)),
        |app: &mut App, at, _: &mut Tx| app.machine.llama_layers = at,
    ));
    let on = LAYERS.get(app.machine.llama_layers).is_some_and(|it| *it > 0);
    // Only of use where it goes to the graphics card.
    if on {
        let free = !app.machine.llama_keep_ollama;
        let switch = Switch::new(free)
            .key("switch")
            .label(texts.llama_free_gpu)
            .hide_label()
            .on_toggle(move |app: &mut App| app.machine.llama_keep_ollama = free)
            .build(&theme.kit)
            .min_h(crucible_theme::size::TARGET)
            .center_y();
        rows.push(
            line(look, texts.llama_free_gpu, Some(texts.llama_free_gpu_detail))
                .key("llama-free")
                .child(switch),
        );
    }
    rows
}
