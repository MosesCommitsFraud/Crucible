//! What threads do by themselves: go on or away after a limit, settle, and work on while nobody looks. The daemon does
//! it, so it is the same for every window.

use crucible_chat::Pace;
use crucible_kit::{Look, dropdown, field, ground};
use crucible_proto::Terms;
use crucible_proto::message::Status;
use crucible_theme::{font, size};
use rune::{El, text};
use rune_kit::{NumberField, SelectOption, Switch, headless::Select};

use super::lines::{FIELD, Pick, held, line_with, put_back};
use super::{Settings, across, chores, group, laters, line, scope, setting, starts, writing};
use crate::app::App;

/// After how many days a thread settles at most.
const LONGEST: f64 = 90.0;

/// One of the rules that are on or off.
struct Rule<'a> {
    key: &'a str,
    name: &'a str,
    detail: &'a str,
    choose: fn(&mut App, usize, &mut rune::Tx),
    has: fn(Terms) -> bool,
}

impl Rule<'_> {
    fn row(&self, app: &App, look: &Look) -> El {
        let switch = [look.texts.off, look.texts.on];
        let has = |it| Some(usize::from((self.has)(it)));
        let stands = (has(app.terms()), has(Terms::default()));
        let detail = if app.is_mixed(self.has) {
            format!("{} {}", self.detail, look.texts.mixed_rules)
        } else {
            self.detail.to_owned()
        };
        setting(look, self.key, self.name, Some(&detail), &switch, stands, self.choose)
    }
}

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    // What a project cannot do differently is only shown there.
    let free = look;
    let look = &Look { fixed: app.scope().map(|_| texts.set_for_all), ..look.clone() };
    // What each computer does by itself, and what is only set here once one of the others is chosen.
    let rules = look;
    let elsewhere = app.scope_home().filter(|it| it.is_some()).map(|_| texts.set_everywhere);
    let free = &Look { fixed: elsewhere, ..free.clone() };
    let look = &Look { fixed: look.fixed.or(elsewhere), ..look.clone() };
    let limits = [
        Rule {
            key: "resume",
            name: texts.resumes_limited,
            detail: texts.resumes_limited_detail,
            choose: |app, at, _| app.change_terms(|it| it.resume = at == 1),
            has: |it| it.resume,
        },
        Rule {
            key: "put-off",
            name: texts.snoozes_limited,
            detail: texts.snoozes_limited_detail,
            choose: |app, at, _| app.change_terms(|it| it.put_off = at == 1),
            has: |it| it.put_off,
        },
    ];
    let merged = Rule {
        key: "merged",
        name: texts.settles_merged,
        detail: texts.settles_merged_detail,
        choose: |app, at, _| app.change_terms(|it| it.merged = at == 1),
        has: |it| it.merged,
    };
    let idle = Rule {
        key: "idle",
        name: texts.settles_idle,
        detail: texts.settles_idle_detail,
        choose: |app, at, _| {
            let settle = if at == 1 { Terms::default().settle } else { 0 };
            app.change_terms(|it| it.settle = settle);
        },
        has: |it| it.settle > 0,
    };
    let keep = Rule {
        key: "keep-pulls",
        name: texts.keeps_pulls,
        detail: texts.keeps_pulls_detail,
        choose: |app, at, _| app.change_terms(|it| it.keep_pulls = at == 1),
        has: |it| it.keep_pulls,
    };
    let background = [
        Rule {
            key: "carry-on",
            name: texts.carries_on,
            detail: texts.carries_on_detail,
            choose: |app, at, _| app.change_terms(|it| it.carry_on = at == 1),
            has: |it| it.carry_on,
        },
        Rule {
            key: "awake",
            name: texts.stays_awake,
            detail: texts.stays_awake_detail,
            choose: |app, at, _| app.change_terms(|it| it.awake = at == 1),
            has: |it| it.awake,
        },
    ];
    let mut settling = vec![merged.row(app, rules), idle.row(app, rules)];
    if app.terms().settle > 0 {
        settling.extend([days(app, rules), keep.row(app, rules)]);
    }
    let pace = pace(app, look, layer);
    let rows = |all: &[Rule]| all.iter().map(|it| it.row(app, rules)).collect::<Vec<_>>();
    let mut between = vec![chores::row_of(app, look, layer)];
    between.extend(rows(&background));
    if let Some(status) = &app.machine.known {
        between.push(talk(status, look));
        between.extend((status.tasks_at_once > 0).then(|| at_once(app, status, look, layer)));
    }
    let across = across::environments(app, look, layer);
    vec![
        scope::whole(app, look, across, layer),
        starts::projects(app, look),
        starts::threads(app, free, look, layer),
        group(look, "snooze", Some(texts.snooze), vec![laters::laters(app, look, layer)]),
        group(look, "limits", Some(texts.usage_limits), rows(&limits)),
        group(look, "settling", Some(texts.settling), settling),
        group(look, "writing", Some(texts.text_generation), writing::titles(app, free, look, pace, layer)),
        group(look, "background", Some(texts.background_work), between),
        group(look, "behaviour", Some(texts.behaviour), own(app, look)),
    ]
}

/// After how many days a thread nothing happens in is settled.
fn days(app: &App, look: &Look) -> El {
    const WIDE: f32 = 96.0;
    let (texts, now, usual) = (look.texts, app.terms().settle, Terms::default().settle);
    let reset =
        (now != usual).then(|| put_back(look, move |app, _| app.change_terms(|it| it.settle = usual)));
    let field = NumberField::new(&app.settle_days)
        .controlled_value(Some(now.into()))
        .label(texts.settle_days)
        .range(1.0..=LONGEST)
        .step(1.0)
        .integer()
        .allow_empty(false)
        .stepper(false)
        .on_edit(|app: &mut App| &mut app.settle_days)
        .on_commit(|app: &mut App, days| {
            let settle = days.map_or(app.terms().settle, |it| it as u32);
            if settle != app.terms().settle {
                app.change_terms(|it| it.settle = settle);
            }
        })
        .build(&look.theme.kit)
        .key("field")
        .size(WIDE, 28.0)
        .fill(ground(look))
        .border(1.0, look.theme.t.input);
    line_with(look, texts.settle_days, Some(texts.settle_days_detail), reset)
        .key("days")
        .child(held(look, field))
}

/// How many subagents may work at once.
fn at_once(app: &App, status: &Status, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    const CHOICES: [u32; 7] = [1, 2, 3, 4, 6, 8, 12];
    let options = CHOICES.map(|it| SelectOption::new(it.to_string(), it.to_string())).to_vec();
    let now = status.tasks_at_once.to_string();
    let face = field(look, &now, FIELD, app.machine.at_once.is_open());
    let choice = Select::new("choice")
        .options(options)
        .label(texts.tasks_at_once)
        .current(Some(&now))
        .open_state(&app.machine.at_once, |app: &mut App| &mut app.machine.at_once)
        .on_choose(|app: &mut App, id, _| {
            if let Ok(most) = id.parse() {
                app.tasks_at_once(most);
            }
        });
    let choice = dropdown(look, choice, face, FIELD, layer);
    line(look, texts.tasks_at_once, Some(texts.tasks_at_once_detail)).key("at-once").child(held(look, choice))
}

/// The switch that holds every message between agents.
fn talk(status: &Status, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let paused = status.agents_paused;
    let detail = if paused { texts.agents_paused_detail } else { texts.agents_talk_detail };
    let waiting = (status.held > 0).then(|| {
        text((texts.messages_waiting)(status.held as usize))
            .key("waiting")
            .font(font::SMALL)
            .color(theme.attention)
    });
    let switch = Switch::new(!paused)
        .key("switch")
        .label(texts.agents_talk)
        .hide_label()
        .on_toggle(move |app: &mut App| app.pause_agents(!paused))
        .build(&theme.kit)
        .min_h(size::TARGET)
        .center_y();
    line(look, texts.agents_talk, Some(detail)).key("talk").children(waiting).child(held(look, switch))
}

/// When what agents write is shown.
fn pace(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    const PACES: [Pace; 2] = [Pace::Whole, Pace::Pieces];
    let texts = look.texts;
    let place = |pace| usize::from(pace == Pace::Pieces);
    let now = app.settings.pace;
    let pick = Pick {
        key: "pace",
        name: texts.streaming,
        detail: Some([texts.streams_whole_detail, texts.streams_pieces_detail][place(now)]),
        choices: &[texts.streams_whole, texts.streams_pieces],
        chosen: Some(place(now)),
        usual: place(Pace::default()),
        wide: 224.0,
        picture: None,
    };
    pick.build(app, look, layer, |app, at, _| app.settings.pace = PACES[at.min(1)])
}

/// What only this window does.
fn own(app: &App, look: &Look) -> Vec<El> {
    let (texts, now, usual) = (look.texts, app.settings, Settings::default());
    let switch = [texts.off, texts.on];
    vec![setting(
        look,
        "suggests",
        texts.next_step,
        Some(texts.next_step_detail),
        &switch,
        (Some(now.suggests.into()), Some(usual.suggests.into())),
        |app, at, _| app.settings.suggests = at == 1,
    )]
}
