//! How much is done without anybody having asked for it, as one choice, and in a dialog piece by piece.

use crucible_kit::{Button, Kind, Look, Size, Texts};
use crucible_proto::{Chores, ChoresWay, Upkeep};
use crucible_theme::icons;
use rune::{El, col, el, row};
use rune_kit::NumberFieldState;

use super::lines::{List, held, line_with, put_back, switch};
use super::seconds::Seconds;
use crate::app::App;
use crate::sheet::Sheet;

/// One of the reasons to wait.
type Part = fn(&mut Chores) -> &mut bool;

const WIDTH: f32 = 576.0;
const FIELD: f32 = 160.0;

#[derive(Default)]
pub struct Tuning {
    /// The dialog is open.
    open: bool,
    fetch: NumberFieldState,
    every: NumberFieldState,
}

fn name(way: ChoresWay, texts: &Texts) -> &'static str {
    match way {
        ChoresWay::Balanced => texts.chores_balanced,
        ChoresWay::Performance => texts.chores_performance,
        ChoresWay::Saver => texts.chores_saver,
    }
}

fn place(way: ChoresWay) -> usize {
    ChoresWay::ALL.iter().position(|it| *it == way).unwrap_or_default()
}

impl App {
    /// Whether something about it is not as its way has it.
    fn chores_own(&self) -> bool {
        let chores = self.terms().chores;
        let upkeep = self.agents.care.upkeep.filter(|_| self.shows_own());
        let every = upkeep.map_or(chores.way.every(), |it| it.every);
        chores != chores.way.chores() || every != chores.way.every()
    }

    /// Whether this computer is among those that are shown. How often it looks for new programs is only known of it.
    fn shows_own(&self) -> bool {
        self.scope_home().is_none_or(|it| it.is_none())
    }

    fn set_every(&mut self, change: impl FnOnce(&mut Upkeep)) {
        if self.shows_own() {
            self.set_upkeep(change);
        }
    }

    fn set_chores_way(&mut self, way: ChoresWay) {
        self.change_terms(|it| it.chores = way.chores());
        self.set_every(|it| it.every = way.every());
    }

    /// Another way takes along what the user has set differently.
    fn change_chores_way(&mut self, way: ChoresWay) {
        let was = self.state.terms.chores.way;
        let kept = |now: bool, old: bool, new: bool| if now == old { new } else { now };
        self.change_terms(|it| {
            let now = it.chores;
            let (old, new) = (now.way.chores(), way.chores());
            it.chores = Chores {
                way,
                fetch: if now.fetch == old.fetch { new.fetch } else { now.fetch },
                locked: kept(now.locked, old.locked, new.locked),
                saving: kept(now.saving, old.saving, new.saving),
                battery: kept(now.battery, old.battery, new.battery),
            };
        });
        self.set_every(|it| {
            if it.every == was.every() {
                it.every = way.every();
            }
        });
    }

    fn change_chores(&mut self, change: impl Fn(&mut Chores)) {
        self.change_terms(|it| change(&mut it.chores));
    }
}

pub fn row_of(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let way = app.terms().chores.way;
    let own = app.chores_own();
    let detail = match (own, way) {
        (true, _) => texts.chores_own.replacen("{}", name(way, texts), 1),
        (_, ChoresWay::Balanced) => texts.chores_balanced_detail.to_owned(),
        (_, ChoresWay::Performance) => texts.chores_performance_detail.to_owned(),
        (_, ChoresWay::Saver) => texts.chores_saver_detail.to_owned(),
    };
    let mut choices = ChoresWay::ALL.map(|it| name(it, texts)).to_vec();
    choices.push(texts.advanced);
    let chosen = if own { ChoresWay::ALL.len() } else { place(way) };
    let list = List {
        key: "chores".into(),
        name: texts.chores,
        choices: &choices,
        chosen: Some(chosen),
        wide: FIELD,
        picture: None,
    };
    let list = list.build(app, look, layer, |app, at, _| match ChoresWay::ALL.get(at) {
        Some(way) => app.set_chores_way(*way),
        None => app.tuning.open = true,
    });
    let more = own.then(|| {
        let open = Button::sign(&icons::SETTINGS, texts.chores_configure).kind(Kind::Outline).size(Size::Sm);
        open.build(look, |app: &mut App| app.tuning.open = true).key("configure")
    });
    let reset = (own || way != ChoresWay::default())
        .then(|| put_back(look, |app, _| app.set_chores_way(ChoresWay::default())));
    let control = row().key("control").gap(8.0).center_y().child(list).children(more);
    line_with(look, texts.chores, Some(&detail), reset).key("chores").child(held(look, control))
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    if !app.tuning.open {
        return;
    }
    let texts = look.texts;
    let mut lists = Vec::new();
    let body = body(app, look, &mut lists);
    let reset = Button::new(texts.reset_all).kind(Kind::Outline);
    let reset = reset.build(look, |app: &mut App| app.set_chores_way(ChoresWay::default()));
    let back = |app: &mut App| app.tuning.open = false;
    let done = Button::new(texts.says_done).kind(Kind::Main).build(look, back);
    Sheet {
        key: "chores-dialog",
        title: texts.chores,
        why: texts.chores_why,
        width: WIDTH,
        body: Some(body),
        buttons: vec![reset.key("reset"), done.key("done")],
        back,
    }
    .fill(|_, _, _| false, look, layer);
    layer.extend(lists);
}

fn body(app: &App, look: &Look, lists: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let now = app.terms().chores;
    let ways = ChoresWay::ALL.map(|it| name(it, texts));
    let way = List {
        key: "chores-way".into(),
        name: texts.chores_way,
        choices: &ways,
        chosen: Some(place(now.way)),
        wide: FIELD,
        picture: None,
    };
    let way = way.build(app, look, lists, |app, at, _| {
        if let Some(way) = ChoresWay::ALL.get(at).copied() {
            app.change_chores_way(way);
        }
    });
    let fetch = Seconds {
        name: texts.chores_fetch,
        now: now.fetch,
        step: 5,
        typed: &app.tuning.fetch,
        place: |app| &mut app.tuning.fetch,
        set: |app, it| app.change_chores(|chores| chores.fetch = it),
    };
    let every = app.agents.care.upkeep.filter(|_| app.shows_own()).map(|it| Seconds {
        name: texts.checks_every,
        now: it.every,
        step: 30,
        typed: &app.tuning.every,
        place: |app| &mut app.tuning.every,
        set: |app, it| app.set_upkeep(|now| now.every = it),
    });
    let counted = |key: &'static str, detail, it: Seconds| {
        line_with(look, it.name, Some(detail), None).key(key).child(it.build(look))
    };
    let mut rows = vec![
        line_with(look, texts.chores_way, Some(texts.chores_way_detail), None).key("way").child(way),
        counted("fetch", texts.chores_fetch_detail, fetch),
    ];
    rows.extend(every.map(|it| counted("every", texts.checks_every_detail, it)));
    let pauses: [(&str, &str, bool, Part); 3] = [
        ("locked", texts.chores_locked, now.locked, |it| &mut it.locked),
        ("saving", texts.chores_saving, now.saving, |it| &mut it.saving),
        ("battery", texts.chores_battery, now.battery, |it| &mut it.battery),
    ];
    rows.extend(pauses.map(|(key, name, on, place)| {
        let switch = switch(look, name, on, move |app, at, _| app.change_chores(|it| *place(it) = at == 1));
        line_with(look, name, None, None).key(key).child(switch)
    }));
    let edge = || el().w_full().h(1.0).fill(t.border);
    let mut all = Vec::new();
    for it in rows {
        if !all.is_empty() {
            all.push(edge());
        }
        all.push(it);
    }
    let card = col().key("rows").w_full().radius(12.0).border(1.0, t.border).fill(t.card).children(all);
    col().child(card)
}
