//! When a shortcut works: an expression over what is going on, such as `!terminalFocus && turnRunning`. Written as
//! T3 Code writes them, see THIRD_PARTY_NOTICES.md.

use std::fmt::{Display, Formatter};
use std::str::FromStr;

/// Nobody writes deeper ones, and a file must not make the window run out of stack.
const DEEPEST: usize = 64;

/// What can be asked for, with those most often wanted first.
pub const KNOWN: [&str; 21] = [
    "terminalFocus",
    "terminalOpen",
    "previewOpen",
    "composerEmpty",
    "isWeb",
    "isDesktop",
    "true",
    "false",
    "composerFocus",
    "draftThreadRoute",
    "editableFocus",
    "filesOpen",
    "isMac",
    "modelPickerOpen",
    "previewFocus",
    "requestPending",
    "rightPanelOpen",
    "settingsOpen",
    "threadOpen",
    "turnRunning",
    "usagePageOpen",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum When {
    Is(String),
    Not(Box<When>),
    /// Two or more, none of them of the same kind.
    All(Vec<When>),
    Any(Vec<When>),
}

impl When {
    pub fn is(name: &str) -> Self {
        Self::Is(name.to_owned())
    }

    pub fn not(self) -> Self {
        Self::Not(Box::new(self))
    }

    /// `every` tells whether all of them have to hold, or any.
    pub fn of(parts: Vec<Self>, every: bool) -> Option<Self> {
        let mut flat = Vec::with_capacity(parts.len());
        for it in parts {
            match it {
                Self::All(inner) if every => flat.extend(inner),
                Self::Any(inner) if !every => flat.extend(inner),
                it => flat.push(it),
            }
        }
        match flat.len() {
            0 | 1 => flat.pop(),
            _ if every => Some(Self::All(flat)),
            _ => Some(Self::Any(flat)),
        }
    }

    pub fn holds(&self, knows: &dyn Fn(&str) -> bool) -> bool {
        match self {
            Self::Is(name) => knows(name),
            Self::Not(it) => !it.holds(knows),
            Self::All(all) => all.iter().all(|it| it.holds(knows)),
            Self::Any(all) => all.iter().any(|it| it.holds(knows)),
        }
    }

    /// The names in it that mean nothing here.
    pub fn unknown(&self) -> Vec<&str> {
        let mut names = Vec::new();
        self.each(&mut |name| {
            if !KNOWN.contains(&name) && !names.contains(&name) {
                names.push(name);
            }
        });
        names
    }

    fn each<'a>(&'a self, tell: &mut impl FnMut(&'a str)) {
        match self {
            Self::Is(name) => tell(name),
            Self::Not(it) => it.each(tell),
            Self::All(all) | Self::Any(all) => all.iter().for_each(|it| it.each(tell)),
        }
    }

    /// The whole with another part at `path`, or without it. The steps of a path count the parts of a group; what is
    /// denied is the only part of its denial. A group with one part left is that part.
    pub fn with(self, path: &[usize], part: Option<Self>) -> Option<Self> {
        let Some((step, rest)) = path.split_first() else { return part };
        let every = matches!(self, Self::All(_));
        match self {
            Self::Is(_) => Some(self),
            Self::Not(it) => it.with(rest, part).map(Self::not),
            Self::All(all) | Self::Any(all) => {
                let parts = all.into_iter().enumerate();
                let parts = parts
                    .filter_map(|(at, it)| if at == *step { it.with(rest, part.clone()) } else { Some(it) });
                Self::of(parts.collect(), every)
            }
        }
    }
}

impl Display for When {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        let part = |it: &Self, f: &mut Formatter| match it {
            Self::Is(_) | Self::Not(_) => write!(f, "{it}"),
            _ => write!(f, "({it})"),
        };
        let (all, between) = match self {
            Self::Is(name) => return f.write_str(name),
            Self::Not(it) => {
                f.write_str("!")?;
                return part(it, f);
            }
            Self::All(all) => (all, " && "),
            Self::Any(all) => (all, " || "),
        };
        for (at, it) in all.iter().enumerate() {
            if at > 0 {
                f.write_str(between)?;
            }
            part(it, f)?;
        }
        Ok(())
    }
}

/// The words are no such expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreadable;

impl FromStr for When {
    type Err = Unreadable;

    fn from_str(words: &str) -> Result<Self, Unreadable> {
        let mut rest = words;
        let when = either(&mut rest, 0)?;
        if rest.trim_start().is_empty() { Ok(when) } else { Err(Unreadable) }
    }
}

fn takes(rest: &mut &str, sign: &str) -> bool {
    let after = rest.trim_start().strip_prefix(sign);
    after.inspect(|it| *rest = it).is_some()
}

fn either(rest: &mut &str, deep: usize) -> Result<When, Unreadable> {
    let mut parts = vec![both(rest, deep)?];
    while takes(rest, "||") {
        parts.push(both(rest, deep)?);
    }
    When::of(parts, false).ok_or(Unreadable)
}

fn both(rest: &mut &str, deep: usize) -> Result<When, Unreadable> {
    let mut parts = vec![one(rest, deep)?];
    while takes(rest, "&&") {
        parts.push(one(rest, deep)?);
    }
    When::of(parts, true).ok_or(Unreadable)
}

fn one(rest: &mut &str, deep: usize) -> Result<When, Unreadable> {
    if deep > DEEPEST {
        return Err(Unreadable);
    }
    if takes(rest, "!") {
        return Ok(one(rest, deep + 1)?.not());
    }
    if takes(rest, "(") {
        let inner = either(rest, deep + 1)?;
        return if takes(rest, ")") { Ok(inner) } else { Err(Unreadable) };
    }
    let words = rest.trim_start();
    let named = |it: char| it.is_ascii_alphanumeric() || "_.-".contains(it);
    let end = words.find(|it| !named(it)).unwrap_or(words.len());
    let begins = words.starts_with(|it: char| it.is_ascii_alphabetic() || it == '_');
    if !begins {
        return Err(Unreadable);
    }
    *rest = &words[end..];
    Ok(When::is(&words[..end]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(words: &str) -> When {
        words.parse().unwrap()
    }

    #[test]
    fn expressions_are_read_and_written() {
        for (words, written) in [
            ("terminalFocus", "terminalFocus"),
            (" ! terminalFocus", "!terminalFocus"),
            ("a&&!b || c", "(a && !b) || c"),
            ("a && (b && c)", "a && b && c"),
            ("!(a || b)", "!(a || b)"),
        ] {
            assert_eq!(read(words).to_string(), written);
            assert_eq!(read(written), read(words));
        }
        for wrong in ["", "a &&", "(a", "a b", "&& a", "1a", "a ! b"] {
            assert_eq!(wrong.parse::<When>(), Err(Unreadable), "{wrong}");
        }
        assert_eq!("(".repeat(100_000).parse::<When>(), Err(Unreadable));
        assert_eq!("!".repeat(100_000).parse::<When>(), Err(Unreadable));
    }

    #[test]
    fn they_hold_as_logic_says() {
        let knows = |name: &str| name == "a";
        for (words, holds) in
            [("a", true), ("!a", false), ("a && b", false), ("a || b", true), ("a && !b", true)]
        {
            assert_eq!(read(words).holds(&knows), holds, "{words}");
        }
        assert_eq!(read("isMac && nothing || nothing").unknown(), ["nothing"]);
    }

    #[test]
    fn parts_are_changed_and_taken_out() {
        let when = read("a && (b || !c)");
        assert_eq!(when.clone().with(&[1, 1, 0], Some(When::is("d"))), Some(read("a && (b || !d)")));
        assert_eq!(when.clone().with(&[1, 0], None), Some(read("a && !c")));
        assert_eq!(when.clone().with(&[0], None), Some(read("b || !c")));
        assert_eq!(when.with(&[], None), None);
    }
}
