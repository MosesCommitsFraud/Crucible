//! What the chosen model can be told: how hard to think, and what else it offers.

use crucible_kit::Texts;
use crucible_proto::{Account, Extra, Model};

use super::current;
use crate::app::{App, Setup};

/// Choices of which one is taken. `None` leaves it to the agent.
pub struct Group {
    /// Without one, how hard the model thinks.
    pub extra: Option<Extra>,
    pub choices: Vec<Option<String>>,
}

impl Group {
    pub fn chosen(&self, setup: &Setup) -> usize {
        let now = self.extra.map_or(setup.effort.as_ref(), |it| setup.extras.get(&it));
        self.choices.iter().position(|it| it.as_ref() == now).unwrap_or(0)
    }

    /// The element of a choice.
    pub fn line_key(&self, id: Option<&String>) -> String {
        format!("{}-{}", self.key(), id.map_or("default", String::as_str))
    }

    pub fn key(&self) -> &'static str {
        match self.extra {
            None => "effort",
            Some(Extra::Speed) => "speed",
            Some(Extra::Thinking) => "thinking",
            Some(Extra::Window) => "window",
            Some(Extra::Unknown) => "unknown",
        }
    }

    pub fn title(&self, texts: &Texts) -> &'static str {
        match self.extra {
            None | Some(Extra::Unknown) => texts.reasoning,
            Some(Extra::Speed) => texts.extra_speed,
            Some(Extra::Thinking) => texts.extra_thinking,
            Some(Extra::Window) => texts.context_window,
        }
    }

    pub fn name(&self, model: Option<&Model>, id: Option<&str>, texts: &Texts) -> String {
        let Some(extra) = self.extra else { return effort_name(id, texts) };
        match (extra, id) {
            (Extra::Speed, None | Some("default")) => texts.extra_normal.into(),
            (Extra::Speed, Some("fast" | "priority")) => texts.extra_fast.into(),
            (Extra::Speed, Some("ultrafast")) => texts.extra_ultrafast.into(),
            (Extra::Thinking, None) => texts.on.into(),
            (Extra::Thinking, Some("off")) => texts.off.into(),
            (Extra::Window, Some("1m")) => texts.extra_large.into(),
            (_, None) => texts.effort_default.into(),
            (_, Some(id)) => {
                let offers = model.into_iter().flat_map(|it| &it.offers);
                let choices = offers.filter(|it| it.extra == extra).flat_map(|it| &it.choices);
                choices.into_iter().find(|it| it.id == id).map_or(id, |it| it.name.as_str()).to_owned()
            }
        }
    }
}

/// `None` leaves it to the agent.
pub fn efforts_of(app: &App) -> Vec<Option<String>> {
    app.account().zip(current(app)).map(|it| efforts(it.0, it.1)).unwrap_or_default()
}

fn efforts(account: &Account, model: &Model) -> Vec<Option<String>> {
    let efforts = model.efforts_in(account);
    if efforts.is_empty() {
        return Vec::new();
    }
    std::iter::once(None).chain(efforts.iter().cloned().map(Some)).collect()
}

/// One kind of what the model offers besides.
fn offer(model: &Model, extra: Extra) -> Option<Group> {
    let offer = model.offers.iter().find(|it| it.extra == extra)?;
    let choices = offer.choices.iter().map(|it| Some(it.id.clone()));
    // Where the usual speed has a name of its own, nothing chosen means that one.
    let named = extra == Extra::Speed && offer.choices.iter().any(|it| it.id == "default");
    Some(Group { extra: Some(extra), choices: (!named).then_some(None).into_iter().chain(choices).collect() })
}

/// What stands first in the column: how hard the model thinks, or else whether it does.
pub fn reasoning(app: &App) -> Option<Group> {
    let efforts = Some(efforts_of(app)).filter(|it| !it.is_empty());
    efforts.map(|choices| Group { extra: None, choices }).or_else(|| offer(current(app)?, Extra::Thinking))
}

/// What the column has a line for each below that.
pub fn others(app: &App) -> Vec<Group> {
    let Some(model) = current(app) else { return Vec::new() };
    let thinking = if efforts_of(app).is_empty() { None } else { offer(model, Extra::Thinking) };
    thinking.into_iter().chain(offer(model, Extra::Window)).collect()
}

/// All that a model can be told, the most important first.
pub fn groups(account: &Account, model: &Model) -> Vec<Group> {
    let efforts = Some(efforts(account, model)).filter(|it| !it.is_empty());
    let efforts = efforts.map(|choices| Group { extra: None, choices });
    let extras = [Extra::Speed, Extra::Thinking, Extra::Window];
    efforts.into_iter().chain(extras.into_iter().filter_map(|it| offer(model, it))).collect()
}

/// Faster costs more, so it has a place of its own at the bottom.
pub fn speeds(app: &App) -> Option<Group> {
    offer(current(app)?, Extra::Speed)
}

/// These are more than another step, so bars alone would not say it.
const ABOVE: [&str; 4] = ["max", "ultra", "ultracode", "persistent"];

/// How many bars are full for one of these choices, and how many there are. More than there are for one above them
/// all, and none where they would say nothing.
pub fn bars(choices: &[Option<String>], chosen: usize) -> Option<(usize, usize)> {
    let above = |it: &str| ABOVE.contains(&it);
    let steps: Vec<_> = choices.iter().flatten().filter(|it| !above(it)).collect();
    let now = choices.get(chosen)?.as_ref()?;
    if !(2..=7).contains(&steps.len()) {
        return None;
    }
    let level = if above(now) { steps.len() + 1 } else { steps.iter().position(|it| *it == now)? + 1 };
    Some((level, steps.len()))
}

pub fn effort_name(effort: Option<&str>, texts: &Texts) -> String {
    match effort {
        None => texts.effort_default.into(),
        Some("low") => texts.effort_low.into(),
        Some("medium") => texts.effort_medium.into(),
        Some("high") => texts.effort_high.into(),
        Some("xhigh") => texts.effort_xhigh.into(),
        Some("max") => texts.effort_max.into(),
        Some("ultra") => texts.effort_ultra.into(),
        Some("persistent") => texts.effort_persistent.into(),
        Some(other) => other.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::bars;

    #[test]
    fn bars_count_the_usual_steps() {
        let of = |names: &[&str]| {
            std::iter::once(None).chain(names.iter().map(|it| Some((*it).to_owned()))).collect::<Vec<_>>()
        };
        let five = of(&["low", "medium", "high", "xhigh", "max"]);
        assert_eq!(bars(&five, 0), None, "left to the agent");
        assert_eq!(bars(&five, 1), Some((1, 4)));
        assert_eq!(bars(&five, 4), Some((4, 4)));
        assert_eq!(bars(&five, 5), Some((5, 4)), "above them all");
        assert_eq!(bars(&of(&["high"]), 1), None);
    }
}
