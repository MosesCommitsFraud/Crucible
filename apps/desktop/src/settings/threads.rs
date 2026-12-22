//! What threads do by themselves: go on or away after a limit, settle, and work on while nobody looks. The daemon does
//! it, so it is the same for every window.

use crucible_chat::Pace;
use crucible_kit::{Look, ground};
use crucible_proto::Terms;
use rune::El;
use rune_kit::NumberField;

use super::lines::{Pick, held, line_with, put_back};
use super::{Settings, group, laters, scope, setting, starts, writing};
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
        let stands = (has(app.state.terms), has(Terms::default()));
        setting(look, self.key, self.name, Some(self.detail), &switch, stands, self.choose)
    }
}

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    // What a project cannot do differently is only shown there.
    let free = look;
    let look = &Look { fixed: app.scope().map(|_| texts.set_for_all), ..look.clone() };
    let limits = [
        Rule {
            key: "resume",
            name: texts.resumes_limited,
            detail: texts.resumes_limited_detail,
            choose: |app, at, _| app.set_terms(Terms { resume: at == 1, ..app.state.terms }),
            has: |it| it.resume,
        },
        Rule {
            key: "put-off",
            name: texts.snoozes_limited,
            detail: texts.snoozes_limited_detail,
            choose: |app, at, _| app.set_terms(Terms { put_off: at == 1, ..app.state.terms }),
            has: |it| it.put_off,
        },
    ];
    let merged = Rule {
        key: "merged",
        name: texts.settles_merged,
        detail: texts.settles_merged_detail,
        choose: |app, at, _| app.set_terms(Terms { merged: at == 1, ..app.state.terms }),
        has: |it| it.merged,
    };
    let idle = Rule {
        key: "idle",
        name: texts.settles_idle,
        detail: texts.settles_idle_detail,
        choose: |app, at, _| {
            let settle = if at == 1 { Terms::default().settle } else { 0 };
            app.set_terms(Terms { settle, ..app.state.terms });
        },
        has: |it| it.settle > 0,
    };
    let keep = Rule {
        key: "keep-pulls",
        name: texts.keeps_pulls,
        detail: texts.keeps_pulls_detail,
        choose: |app, at, _| app.set_terms(Terms { keep_pulls: at == 1, ..app.state.terms }),
        has: |it| it.keep_pulls,
    };
    let background = [
        Rule {
            key: "carry-on",
            name: texts.carries_on,
            detail: texts.carries_on_detail,
            choose: |app, at, _| app.set_terms(Terms { carry_on: at == 1, ..app.state.terms }),
            has: |it| it.carry_on,
        },
        Rule {
            key: "awake",
            name: texts.stays_awake,
            detail: texts.stays_awake_detail,
            choose: |app, at, _| app.set_terms(Terms { awake: at == 1, ..app.state.terms }),
            has: |it| it.awake,
        },
    ];
    let mut settling = vec![merged.row(app, look), idle.row(app, look)];
    if app.state.terms.settle > 0 {
        settling.extend([days(app, look), keep.row(app, look)]);
    }
    let rows = |rules: &[Rule]| rules.iter().map(|it| it.row(app, look)).collect();
    let pace = pace(app, look, layer);
    vec![
        scope::sentence(app, free, layer),
        starts::projects(app, look),
        starts::threads(app, free, look, layer),
        group(look, "snooze", Some(texts.snooze), vec![laters::laters(app, look, layer)]),
        group(look, "limits", Some(texts.usage_limits), rows(&limits)),
        group(look, "settling", Some(texts.settling), settling),
        group(look, "writing", Some(texts.text_generation), writing::titles(app, look, pace, layer)),
        group(look, "background", Some(texts.background_work), rows(&background)),
        group(look, "behaviour", Some(texts.behaviour), own(app, look)),
    ]
}

/// After how many days a thread nothing happens in is settled.
fn days(app: &App, look: &Look) -> El {
    const WIDE: f32 = 96.0;
    let (texts, now, usual) = (look.texts, app.state.terms.settle, Terms::default().settle);
    let reset = (now != usual)
        .then(|| put_back(look, move |app, _| app.set_terms(Terms { settle: usual, ..app.state.terms })));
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
            let settle = days.map_or(app.state.terms.settle, |it| it as u32);
            if settle != app.state.terms.settle {
                app.set_terms(Terms { settle, ..app.state.terms });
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
