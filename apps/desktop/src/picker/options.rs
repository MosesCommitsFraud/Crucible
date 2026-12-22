//! What the chosen model can be told: how hard to think, and what else it offers.

use crucible_kit::Texts;
use crucible_proto::Extra;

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

    pub fn name(&self, app: &App, id: Option<&str>, texts: &Texts) -> String {
        let Some(extra) = self.extra else { return effort_name(id, texts) };
        match (extra, id) {
            (Extra::Speed, None | Some("default")) => texts.extra_normal.into(),
            (Extra::Speed, Some("fast" | "priority")) => texts.extra_fast.into(),
            (Extra::Thinking, None) => texts.on.into(),
            (Extra::Thinking, Some("off")) => texts.off.into(),
            (Extra::Window, Some("1m")) => texts.extra_large.into(),
            (_, None) => texts.effort_default.into(),
            (_, Some(id)) => {
                let offers = current(app).into_iter().flat_map(|it| &it.offers);
                let choices = offers.filter(|it| it.extra == extra).flat_map(|it| &it.choices);
                choices.into_iter().find(|it| it.id == id).map_or(id, |it| it.name.as_str()).to_owned()
            }
        }
    }
}

/// `None` leaves it to the agent.
pub fn efforts_of(app: &App) -> Vec<Option<String>> {
    let efforts = current(app).zip(app.account()).map(|(model, account)| model.efforts_in(account));
    let efforts = efforts.unwrap_or_default();
    if efforts.is_empty() {
        return Vec::new();
    }
    std::iter::once(None).chain(efforts.iter().cloned().map(Some)).collect()
}

/// One kind of what the model offers besides.
fn offer(app: &App, extra: Extra) -> Option<Group> {
    let offer = current(app)?.offers.iter().find(|it| it.extra == extra)?;
    let choices = offer.choices.iter().map(|it| Some(it.id.clone()));
    // Where the usual speed has a name of its own, nothing chosen means that one.
    let named = extra == Extra::Speed && offer.choices.iter().any(|it| it.id == "default");
    Some(Group { extra: Some(extra), choices: (!named).then_some(None).into_iter().chain(choices).collect() })
}

/// What stands first in the column: how hard the model thinks, or else whether it does.
pub fn reasoning(app: &App) -> Option<Group> {
    let efforts = Some(efforts_of(app)).filter(|it| !it.is_empty());
    efforts.map(|choices| Group { extra: None, choices }).or_else(|| offer(app, Extra::Thinking))
}

/// What the column has a line for each below that.
pub fn others(app: &App) -> Vec<Group> {
    let thinking = if efforts_of(app).is_empty() { None } else { offer(app, Extra::Thinking) };
    thinking.into_iter().chain(offer(app, Extra::Window)).collect()
}

/// Faster costs more, so it has a place of its own at the bottom.
pub fn speeds(app: &App) -> Option<Group> {
    offer(app, Extra::Speed)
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
