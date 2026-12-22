//! What models cost where the user says so: the window with the table for it, and what of it goes to which computer.

mod table;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crucible_proto::{Failure, Price, Prices};
use rune::{TextEdit, Tx};
use rune_kit::MenuState;

use super::Home;
use crate::app::App;
use crate::others::Reach;
pub use table::dialog;

/// For what there is a price. Those of the cache may be left out.
const RATES: usize = 4;
const NEEDED: usize = 2;

/// A field of the table, and what it held before.
#[derive(Default)]
struct Cell {
    text: TextEdit,
    was: String,
    /// The computers differ, so it stays as each has it until something is written.
    mixed: bool,
}

impl Cell {
    fn of(values: &[Option<String>]) -> Self {
        let first = values.first().cloned().flatten().unwrap_or_default();
        let mixed = values.iter().any(|it| it.as_deref().unwrap_or_default() != first);
        let was = if mixed { String::new() } else { first };
        Self { text: TextEdit::new(&was), was, mixed }
    }

    fn written(&self) -> &str {
        self.text.text.trim()
    }

    fn changed(&self) -> bool {
        self.written() != self.was
    }
}

struct Row {
    key: usize,
    model: TextEdit,
    /// It is not kept anywhere yet.
    new: bool,
    /// Goes back to what the maker charges.
    reset: bool,
    counts_as: Cell,
    rates: [Cell; RATES],
}

impl Row {
    fn new(key: usize, model: &str) -> Self {
        let (counts_as, rates) = Default::default();
        Self { key, model: TextEdit::new(model), new: true, reset: false, counts_as, rates }
    }

    fn known(key: usize, model: &str, all: &[&Prices]) -> Self {
        let own: Vec<_> = all.iter().map(|it| it.own.get(model)).collect();
        let cell = |of: fn(&Price) -> Option<f64>| {
            Cell::of(&own.iter().map(|it| it.and_then(of).map(|it| it.to_string())).collect::<Vec<_>>())
        };
        Self {
            new: false,
            counts_as: Cell::of(&all.iter().map(|it| it.counts_as.get(model).cloned()).collect::<Vec<_>>()),
            rates: [
                cell(|it| Some(it.input)),
                cell(|it| Some(it.output)),
                cell(|it| it.cache_read),
                cell(|it| it.cache_write),
            ],
            ..Self::new(key, model)
        }
    }

    fn name(&self) -> &str {
        self.model.text.trim()
    }

    fn priced(&self) -> bool {
        self.rates.iter().any(|it| !it.written().is_empty())
    }

    /// Nothing was written into it.
    fn empty(&self) -> bool {
        self.new && self.name().is_empty() && self.counts_as.written().is_empty() && !self.priced()
    }

    fn changed(&self) -> bool {
        match self.new {
            true => !self.empty(),
            false => self.reset || self.counts_as.changed() || self.rates.iter().any(Cell::changed),
        }
    }
}

/// Why a line cannot be kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wrong {
    Nameless,
    Twice,
    Itself,
    Round,
    /// The rate at this place is needed.
    Missing(usize),
    Number,
    /// Nothing was written yet, which needs no words.
    Unfinished,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Model,
    CountsAs,
    Rate(usize),
}

/// How far a computer is with what it was told.
enum Told {
    Saving,
    Saved,
    Failed(Failure),
}

#[derive(Default)]
pub struct Editing {
    /// The computers it is for. All of them if nothing else was chosen.
    chosen: Option<BTreeSet<Home>>,
    kept: BTreeMap<Home, Result<Prices, Failure>>,
    rows: Vec<Row>,
    next: usize,
    told: BTreeMap<Home, Told>,
    menu: MenuState,
    /// The model it was opened for.
    first: Option<String>,
    spare: TextEdit,
}

impl Editing {
    fn is_chosen(&self, home: &Home) -> bool {
        self.chosen.as_ref().is_none_or(|it| it.contains(home))
    }

    /// Those that said what they keep.
    fn known(&self) -> Vec<(&Home, &Prices)> {
        let known = self.kept.iter().filter(|it| self.is_chosen(it.0));
        known.filter_map(|(home, it)| Some((home, it.as_ref().ok()?))).collect()
    }

    fn saving(&self) -> bool {
        self.told.values().any(|it| matches!(it, Told::Saving))
    }

    fn failed(&self) -> bool {
        self.told.values().any(|it| matches!(it, Told::Failed(_)))
    }

    fn changed(&self) -> bool {
        self.rows.iter().any(Row::changed)
    }

    /// Puts together again what the computers keep, unless something was written already.
    fn fill(&mut self) {
        if self.changed() && self.first.is_none() {
            return;
        }
        let prices: Vec<Prices> = self.known().into_iter().map(|it| it.1.clone()).collect();
        let all: Vec<&Prices> = prices.iter().collect();
        let models: BTreeSet<_> =
            all.iter().flat_map(|it| it.own.keys().chain(it.counts_as.keys())).collect();
        self.rows = models.iter().enumerate().map(|(key, it)| Row::known(key, it, &all)).collect();
        self.next = self.rows.len();
        let first = self.first.clone();
        if let Some(model) = first.filter(|it| !models.contains(it)) {
            self.add(&model);
        }
    }

    fn add(&mut self, model: &str) -> usize {
        let key = self.next;
        self.rows.push(Row::new(key, model));
        self.next += 1;
        key
    }

    fn cell(&mut self, key: usize, field: Field) -> &mut TextEdit {
        // Whoever writes has seen what is there, so it is not put together again.
        self.first = None;
        let Some(row) = self.rows.iter_mut().find(|it| it.key == key) else { return &mut self.spare };
        match field {
            Field::Model => &mut row.model,
            Field::CountsAs => &mut row.counts_as.text,
            Field::Rate(at) => &mut row.rates[at].text,
        }
    }

    /// The first line that cannot be kept as it is, and the others that cannot.
    fn wrong(&self) -> BTreeMap<usize, Wrong> {
        let mut wrong = BTreeMap::new();
        for (_, prices) in self.known() {
            wrong.extend(self.applied(prices).err().into_iter().flatten());
        }
        for row in self.rows.iter().filter(|it| it.new && !it.empty()) {
            let same = |it: &&Row| it.key != row.key && it.name() == row.name();
            if row.name().is_empty() {
                wrong.insert(row.key, Wrong::Nameless);
            } else if self.rows.iter().any(|it| same(&it)) {
                wrong.insert(row.key, Wrong::Twice);
            } else if row.counts_as.written().is_empty() && !row.priced() {
                wrong.insert(row.key, Wrong::Unfinished);
            }
        }
        wrong
    }

    /// What a computer that keeps `prices` is to keep now.
    fn applied(&self, prices: &Prices) -> Result<Prices, BTreeMap<usize, Wrong>> {
        let (mut next, mut wrong) = (prices.clone(), BTreeMap::new());
        for row in self.rows.iter().filter(|it| it.changed()) {
            let model = row.name().to_owned();
            if row.reset {
                next.own.remove(&model);
                next.counts_as.remove(&model);
                continue;
            }
            let other = match row.counts_as.changed() {
                true => Some(row.counts_as.written().to_owned()).filter(|it| !it.is_empty()),
                false => next.counts_as.get(&model).cloned(),
            };
            if let Some(other) = other {
                if other == model {
                    wrong.insert(row.key, Wrong::Itself);
                }
                next.own.remove(&model);
                next.counts_as.insert(model, other);
                continue;
            }
            next.counts_as.remove(&model);
            let before = next.own.get(&model).copied();
            if before.is_none() && !row.new && !row.priced() {
                continue;
            }
            match priced(row, before) {
                Ok(price) => drop(next.own.insert(model, price)),
                Err(why) => drop(wrong.insert(row.key, why)),
            }
        }
        for row in self.rows.iter().filter(|it| it.changed() && !it.reset) {
            let mut at = row.name();
            let mut steps = 0;
            while let Some(other) = next.counts_as.get(at).filter(|_| steps <= next.counts_as.len()) {
                (at, steps) = (other, steps + 1);
            }
            if steps > next.counts_as.len() {
                wrong.entry(row.key).or_insert(Wrong::Round);
            }
        }
        if wrong.is_empty() { Ok(next) } else { Err(wrong) }
    }
}

/// The price of a line. What was not written stays as it was `before`.
fn priced(row: &Row, before: Option<Price>) -> Result<Price, Wrong> {
    let before = before.map(|it| [Some(it.input), Some(it.output), it.cache_read, it.cache_write]);
    let mut rates = before.unwrap_or_default();
    for (at, cell) in row.rates.iter().enumerate() {
        if row.new || cell.changed() {
            rates[at] = match cell.written() {
                "" => None,
                it => Some(rate(it).ok_or(Wrong::Number)?),
            };
        }
        if at < NEEDED && rates[at].is_none() {
            return Err(Wrong::Missing(at));
        }
    }
    let [input, output, cache_read, cache_write] = rates;
    let (input, output) = (input.unwrap_or_default(), output.unwrap_or_default());
    Ok(Price { input, output, cache_read, cache_write })
}

fn rate(said: &str) -> Option<f64> {
    said.replace(',', ".").parse().ok().filter(|it: &f64| it.is_finite() && *it >= 0.0)
}

impl App {
    /// The computers that can be asked right now.
    fn price_places(&self) -> Vec<Home> {
        let there = self.places().filter(|it| it.reach.is_none_or(|it| *it == Reach::Connected));
        there.map(|it| it.home()).collect()
    }

    /// `model` gets a line of its own if there is none for it.
    pub fn edit_prices(&mut self, model: Option<String>) {
        let away = &self.spending.away;
        let shown: BTreeSet<Home> =
            self.places().map(|it| it.home()).filter(|it| !away.contains(it)).collect();
        let chosen = (!away.is_empty()).then_some(shown);
        let mut editing = Editing { chosen, first: model, ..Editing::default() };
        editing.fill();
        self.spending.prices = Some(editing);
        self.ask_prices();
    }

    fn ask_prices(&self) {
        if let Some(link) = &self.link {
            self.price_places().iter().for_each(|it| link.prices(it.as_deref(), None));
        }
    }

    pub fn prices_known(&mut self, home: Option<Arc<str>>, result: Result<Prices, Failure>) {
        let home = home.map(|it| it.to_string());
        let Some(editing) = &mut self.spending.prices else { return };
        let told = editing.told.get_mut(&home).filter(|it| matches!(it, Told::Saving));
        let saved = told.is_some();
        match (told, result) {
            // What it keeps is still known.
            (Some(told), Err(failure)) => *told = Told::Failed(failure),
            (told, result) => {
                if let Some(told) = told {
                    *told = Told::Saved;
                }
                editing.kept.insert(home.clone(), result);
            }
        }
        if saved {
            if !editing.saving() && !editing.failed() {
                editing.rows.clear();
                editing.fill();
            }
            // What was asked before still counts with the old prices, and may come last if both are on their way.
            let counted = self.spending.of(home.as_deref());
            counted.outdated = [counted.asking, counted.reading];
            self.ask_spent_of(home.as_deref());
        } else {
            editing.fill();
        }
    }

    /// Whether some computer said what it keeps, so that something can be saved.
    #[cfg(test)]
    pub fn prices_told(&self) -> bool {
        self.spending.prices.as_ref().is_some_and(|it| !it.known().is_empty())
    }

    /// Tells the computers, or once some of them failed only those.
    fn save_prices(&mut self) {
        let (Some(editing), Some(link)) = (&mut self.spending.prices, &self.link) else { return };
        if editing.saving() || !editing.wrong().is_empty() {
            return;
        }
        let again = editing.failed();
        let to = editing
            .known()
            .into_iter()
            .filter(|(home, _)| !again || matches!(editing.told.get(*home), Some(Told::Failed(_))));
        let to: Vec<(Home, Prices)> =
            to.filter_map(|(home, it)| Some((home.clone(), editing.applied(it).ok()?))).collect();
        for (home, prices) in to {
            link.prices(home.as_deref(), Some(prices));
            editing.told.insert(home, Told::Saving);
        }
    }

    fn change_prices(&mut self, change: impl FnOnce(&mut Editing)) {
        if let Some(editing) = &mut self.spending.prices {
            change(editing);
        }
    }

    fn add_price(&mut self, tx: &mut Tx) {
        self.change_prices(|it| {
            it.first = None;
            it.told.clear();
            let key = it.add("");
            tx.focus_when_shown(table::model_key(key), false);
        });
    }

    fn price_cell(&mut self, key: usize, field: Field) -> &mut TextEdit {
        let editing = self.spending.prices.get_or_insert_default();
        editing.told.clear();
        editing.cell(key, field)
    }
}

#[cfg(test)]
mod tests {
    use crucible_proto::Elsewhere;

    use super::*;

    fn price(input: f64) -> Price {
        Price { input, output: 8.0, ..Price::default() }
    }

    fn keeping(all: &[(&str, Prices)]) -> Editing {
        let mut editing = Editing::default();
        for (home, prices) in all {
            let home = (!home.is_empty()).then(|| (*home).to_owned());
            editing.kept.insert(home, Ok(prices.clone()));
        }
        editing.fill();
        editing
    }

    fn with(models: &[(&str, f64)]) -> Prices {
        let own = models.iter().map(|it| (it.0.to_owned(), price(it.1))).collect();
        Prices { own, ..Prices::default() }
    }

    fn write(editing: &mut Editing, key: usize, field: Field, words: &str) {
        *editing.cell(key, field) = TextEdit::new(words);
    }

    #[test]
    fn what_computers_say_differently_stays_until_it_is_written() {
        let mut editing = keeping(&[("", with(&[("a", 1.0)])), ("other", with(&[("a", 2.0)]))]);
        assert!(editing.rows[0].rates[0].mixed && !editing.rows[0].rates[1].mixed);
        write(&mut editing, 0, Field::Rate(1), "9,5");
        assert!(editing.wrong().is_empty());
        let inputs: Vec<_> =
            editing.known().iter().map(|it| editing.applied(it.1).unwrap().own["a"]).collect();
        assert_eq!(
            inputs.iter().map(|it| (it.input, it.output)).collect::<Vec<_>>(),
            [(1.0, 9.5), (2.0, 9.5)]
        );
    }

    #[test]
    fn a_line_says_why_it_cannot_be_kept() {
        let mut editing = keeping(&[("", with(&[("a", 1.0)]))]);
        let key = editing.add("");
        assert!(editing.wrong().is_empty() && !editing.changed(), "an empty one does not count");
        write(&mut editing, key, Field::Rate(0), "1");
        assert_eq!(editing.wrong()[&key], Wrong::Nameless);
        write(&mut editing, key, Field::Model, "a");
        assert_eq!(editing.wrong()[&key], Wrong::Twice);
        write(&mut editing, key, Field::Model, "b");
        assert_eq!(editing.wrong()[&key], Wrong::Missing(1));
        write(&mut editing, key, Field::Rate(1), "-1");
        assert_eq!(editing.wrong()[&key], Wrong::Number);
        write(&mut editing, key, Field::Rate(0), "");
        write(&mut editing, key, Field::Rate(1), "");
        assert_eq!(editing.wrong()[&key], Wrong::Unfinished);
        write(&mut editing, key, Field::CountsAs, "b");
        assert_eq!(editing.wrong()[&key], Wrong::Itself);
        write(&mut editing, key, Field::CountsAs, "a");
        assert!(editing.wrong().is_empty());
        write(&mut editing, 0, Field::CountsAs, "b");
        assert_eq!(editing.wrong().into_values().collect::<Vec<_>>(), [Wrong::Round; 2]);
    }

    #[test]
    fn a_model_that_counts_as_another_has_no_price_of_its_own() {
        let mut editing = keeping(&[("", with(&[("a", 1.0), ("b", 2.0)]))]);
        write(&mut editing, 0, Field::CountsAs, "b");
        editing.rows[1].reset = true;
        let next = editing.applied(editing.known()[0].1).unwrap();
        assert!(next.own.is_empty() && next.counts_as["a"] == "b");
    }

    #[test]
    fn what_was_asked_before_the_prices_changed_is_asked_again() {
        let mut app = App::new();
        app.spending.of(None).reading = true;
        let mut editing = keeping(&[("", with(&[("a", 1.0)]))]);
        editing.told.insert(None, Told::Saving);
        app.spending.prices = Some(editing);
        app.prices_known(None, Ok(with(&[("a", 2.0)])));
        assert_eq!(app.spending.here.outdated, [false, true]);
        app.elsewhere_known(None, Ok(Elsewhere::default()));
        assert_eq!(app.spending.here.outdated, [false, false]);
    }
}
