//! In which order the card with the details of a thread shows its blocks.

use crucible_kit::Texts;
use serde::de::IntoDeserializer;
use serde::de::value::{Error, StringDeserializer};
use serde::{Deserialize, Serialize};

/// What can be moved on the card. The names are written down in the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Block {
    Environment,
    OpenIn,
    Branch,
    Git,
    Repositories,
    Scripts,
    Usage,
    Course,
    Context,
    MachineLoad,
    Servers,
    Lineage,
    Team,
    Tasks,
}

/// Blocks of the same kind that follow each other share one section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Machine,
    Work,
    Meters,
}

/// A block that is only signs at the end of the line of another one, after that one.
pub type Beside = (Block, Block);

impl Block {
    pub const ALL: [Self; 14] = [
        Self::Environment,
        Self::OpenIn,
        Self::Branch,
        Self::Git,
        Self::Repositories,
        Self::Scripts,
        Self::Usage,
        Self::Course,
        Self::Context,
        Self::MachineLoad,
        Self::Servers,
        Self::Lineage,
        Self::Team,
        Self::Tasks,
    ];

    pub fn group(self) -> Option<Group> {
        match self {
            Self::Environment => Some(Group::Machine),
            Self::OpenIn | Self::Branch | Self::Git | Self::Repositories | Self::Scripts => Some(Group::Work),
            Self::Usage | Self::Course | Self::Context | Self::MachineLoad => Some(Group::Meters),
            _ => None,
        }
    }

    pub fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::Environment => texts.show_environment,
            Self::OpenIn => texts.open_in_editor,
            Self::Scripts => texts.project_actions,
            Self::Branch => texts.show_branch,
            Self::Git => texts.show_git,
            Self::Repositories => texts.repositories,
            Self::Servers => texts.servers,
            Self::Lineage => texts.lineage,
            Self::Team => texts.show_team,
            Self::Tasks => texts.show_tasks,
            Self::Usage => texts.usage_limits,
            Self::Course => texts.show_course,
            Self::Context => texts.show_context,
            Self::MachineLoad => texts.show_load,
        }
    }
}

/// Empty as long as nothing was moved, so that another usual order reaches everybody who never did.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Vec<String>", into = "Vec<Block>")]
pub struct Order(Vec<Block>);

impl Order {
    /// All blocks. One that was not there yet when the order was chosen follows the one it usually does.
    pub fn all(&self) -> Vec<Block> {
        let mut all = self.0.clone();
        for (at, block) in Block::ALL.into_iter().enumerate() {
            if !all.contains(&block) {
                let before = at.checked_sub(1).map(|it| Block::ALL[it]);
                let place = all.iter().position(|it| Some(*it) == before).map_or(0, |it| it + 1);
                all.insert(place, block);
            }
        }
        all
    }

    /// Whether `next` comes right after `block`.
    pub fn follows(&self, block: Block, next: Block) -> bool {
        self.all().windows(2).any(|it| it == [block, next])
    }

    /// Puts a block where `target` is, which makes room towards where it came from. What stands `beside` another one
    /// goes with that.
    pub fn put(&mut self, block: Block, target: Block, beside: &[Beside]) {
        let mut all = self.all();
        all.retain(|it| !beside.iter().any(|(_, other)| other == it));
        let place = |it| all.iter().position(|other| *other == it);
        let (Some(from), Some(to)) = (place(block), place(target)) else { return };
        let moved = all.remove(from);
        all.insert(to, moved);
        for (block, other) in beside {
            let after = all.iter().position(|it| it == block).map_or(all.len(), |it| it + 1);
            all.insert(after, *other);
        }
        self.0 = if all == Block::ALL { Vec::new() } else { all };
    }

    pub fn is_usual(&self) -> bool {
        self.0.is_empty()
    }
}

/// Names that this version does not know are left out.
impl From<Vec<String>> for Order {
    fn from(names: Vec<String>) -> Self {
        let mut all = Vec::new();
        for name in names {
            let name: StringDeserializer<Error> = name.into_deserializer();
            if let Some(block) = Block::deserialize(name).ok().filter(|it| !all.contains(it)) {
                all.push(block);
            }
        }
        Self(all)
    }
}

impl From<Order> for Vec<Block> {
    fn from(order: Order) -> Self {
        order.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_takes_the_place_of_another() {
        let mut order = Order::default();
        order.put(Block::Environment, Block::Branch, &[]);
        assert_eq!(order.all()[..4], [Block::OpenIn, Block::Branch, Block::Environment, Block::Git]);
        order.put(Block::Environment, Block::OpenIn, &[]);
        assert!(order.is_usual());
        assert_eq!(serde_json::to_string(&order).unwrap(), "[]");
    }

    #[test]
    fn what_stands_beside_a_block_goes_with_it() {
        let beside = [(Block::Environment, Block::OpenIn), (Block::Branch, Block::Git)];
        let mut order = Order::default();
        order.put(Block::Environment, Block::Branch, &beside);
        assert_eq!(order.all()[..4], [Block::Branch, Block::Git, Block::Environment, Block::OpenIn]);
        assert!(order.follows(Block::Branch, Block::Git) && !order.follows(Block::Git, Block::Branch));
        order.put(Block::Branch, Block::Environment, &beside);
        assert!(order.is_usual());
    }

    #[test]
    fn a_kept_order_gets_what_is_new_and_loses_what_is_gone() {
        let kept = r#"["git", "gone", "branch", "git", "machine_load"]"#;
        let order: Order = serde_json::from_str(kept).unwrap();
        let all = order.all();
        assert_eq!(all.len(), Block::ALL.len());
        assert_eq!(all[..3], [Block::Environment, Block::OpenIn, Block::Git]);
        assert_eq!(all[3..6], [Block::Repositories, Block::Scripts, Block::Usage]);
        assert_eq!(all[8..10], [Block::Branch, Block::MachineLoad]);
    }
}
