//! Which keys do what, and when. What the user changed stands in a file of its own that can be edited by hand.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use rune::{Chord, KeyPlatform};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use super::Shortcut;
use super::when::When;

/// Keys that do something.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub of: Shortcut,
    pub keys: Chord,
    /// Always, if there is none.
    pub when: Option<When>,
}

impl Rule {
    /// The keys are kept, so that it is known which ones were taken away.
    pub fn is_off(&self) -> bool {
        matches!(&self.when, Some(When::Is(it)) if it == "false")
    }

    pub fn off(&self) -> Self {
        Self { when: Some(When::is("false")), ..self.clone() }
    }

    /// Whether both could be meant when their keys are pressed.
    fn meets(&self, other: &Self) -> bool {
        let always = |it: &Self| it.when.as_ref().is_none_or(|it| *it == When::is("true"));
        self.keys.same_keys(&other.keys, KeyPlatform::current())
            && !self.is_off()
            && !other.is_off()
            && (always(self) || always(other) || self.when == other.when)
    }

    fn written(&self) -> Written {
        let when = self.when.as_ref().map(ToString::to_string);
        Written { key: self.keys.to_string(), command: self.of.id().into(), when }
    }
}

/// How one stands in the file.
#[derive(Serialize, Deserialize)]
struct Written {
    key: String,
    command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    when: Option<String>,
}

impl Written {
    fn read(self) -> Option<Rule> {
        let when = self.when.filter(|it| !it.trim().is_empty());
        let when = when.map(|it| it.parse()).transpose().ok()?;
        Some(Rule { of: Shortcut::of(&self.command)?, keys: self.key.parse().ok()?, when })
    }
}

static USUAL: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let written = Shortcut::ALL.iter().flat_map(|of| of.usual().iter().map(move |it| (*of, *it)));
    let read = written.map(|(of, (keys, when))| {
        let when = (!when.is_empty()).then(|| when.parse().ok()).flatten();
        Some(Rule { of, keys: keys.parse().ok()?, when })
    });
    // A test makes sure that there are no others.
    read.flatten().collect()
});

/// The rules of the user. A command that is in them does nothing by its usual keys.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shortcuts {
    own: Vec<Rule>,
    /// Lines of the file that mean nothing here, perhaps from a newer version.
    unknown: Vec<Value>,
}

impl Shortcuts {
    /// The later one wins where two fit the same keys.
    pub fn all(&self) -> impl DoubleEndedIterator<Item = &Rule> {
        let kept = USUAL.iter().filter(|it| !self.is_changed(it.of));
        kept.chain(&self.own)
    }

    fn is_changed(&self, of: Shortcut) -> bool {
        self.own.iter().any(|it| it.of == of)
    }

    pub fn is_usual(rule: &Rule) -> bool {
        USUAL.contains(rule)
    }

    /// The keys that do this, those that are said first.
    pub fn keys(&self, of: Shortcut) -> Option<Chord> {
        self.all().find(|it| it.of == of && !it.is_off()).map(|it| it.keys)
    }

    /// The usual rule that this one stands for: the same, or one that is missing now.
    pub fn usual(&self, rule: &Rule) -> Option<&'static Rule> {
        let own = || USUAL.iter().filter(|it| it.of == rule.of);
        let has = |usual: &Rule| {
            let mut all = self.all().filter(|it| it.of == usual.of && it.keys == usual.keys);
            all.any(|it| it.when == usual.when || it.is_off())
        };
        own()
            .find(|it| *it == rule)
            .or_else(|| own().find(|it| rule.is_off() && it.keys == rule.keys))
            .or_else(|| own().find(|it| it.when == rule.when && !has(it)))
            .or_else(|| own().find(|it| it.when == rule.when))
            .or_else(|| own().find(|it| !has(it)))
            .or_else(|| own().next())
    }

    /// What else these keys could mean.
    pub fn conflicts(&self, rule: &Rule, instead: Option<&Rule>) -> Vec<Shortcut> {
        let others = self.all().filter(|it| Some(*it) != instead && it.of != rule.of && it.meets(rule));
        let mut all: Vec<_> = others.map(|it| it.of).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// Takes a rule up, in the place of another if there is one.
    pub fn put(&mut self, rule: Rule, instead: Option<&Rule>) {
        self.change(rule.of, |rules| match rules.iter().position(|it| Some(it) == instead) {
            Some(at) => rules[at] = rule,
            None => rules.push(rule),
        });
    }

    /// The last one of a command leaves its usual keys behind, but off.
    pub fn remove(&mut self, rule: &Rule) {
        let usual = self.usual(rule).map(Rule::off);
        self.change(rule.of, |rules| {
            rules.retain(|it| it != rule);
            if rules.is_empty() {
                rules.extend(usual);
            }
        });
    }

    fn change(&mut self, of: Shortcut, change: impl FnOnce(&mut Vec<Rule>)) {
        let mut rules: Vec<_> = self.all().filter(|it| it.of == of).cloned().collect();
        change(&mut rules);
        let mut some: Vec<Rule> = Vec::with_capacity(rules.len());
        for it in rules {
            if !some.contains(&it) {
                some.push(it);
            }
        }
        self.own.retain(|it| it.of != of);
        if !some.iter().eq(USUAL.iter().filter(|it| it.of == of)) {
            self.own.extend(some);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.own.is_empty() && self.unknown.is_empty()
    }
}

impl Serialize for Shortcuts {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        #[serde(untagged)]
        enum Line<'a> {
            Rule(Written),
            Unknown(&'a Value),
        }
        let own = self.own.iter().map(|it| Line::Rule(it.written()));
        to.collect_seq(own.chain(self.unknown.iter().map(Line::Unknown)))
    }
}

impl<'de> Deserialize<'de> for Shortcuts {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum File {
            Rules(Vec<Value>),
            /// How they were kept until the end of 2026: the keys by the name of what they do, or `none`.
            Former(BTreeMap<String, String>),
        }
        let mut read = Self::default();
        match File::deserialize(from)? {
            File::Rules(lines) => {
                for line in lines {
                    match serde_json::from_value::<Written>(line.clone()).ok().and_then(Written::read) {
                        Some(rule) => read.own.push(rule),
                        None => read.unknown.push(line),
                    }
                }
            }
            File::Former(all) => {
                for (name, keys) in all {
                    let Some(of) = Shortcut::former(&name) else { continue };
                    let usual = USUAL.iter().find(|it| it.of == of);
                    let when = usual.and_then(|it| it.when.clone());
                    let chords = keys.split(", ").filter_map(|it| it.parse().ok());
                    let own: Vec<_> = chords.map(|keys| Rule { of, keys, when: when.clone() }).collect();
                    if own.is_empty() && keys != "none" {
                        continue;
                    }
                    let own = if own.is_empty() { usual.map(Rule::off).into_iter().collect() } else { own };
                    read.change(of, |rules| *rules = own);
                }
            }
        }
        Ok(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(of: Shortcut, keys: &str, when: &str) -> Rule {
        let when = (!when.is_empty()).then(|| when.parse().unwrap());
        Rule { of, keys: keys.parse().unwrap(), when }
    }

    #[test]
    fn every_usual_rule_can_be_read() {
        let written: usize = Shortcut::ALL.iter().map(|it| it.usual().len()).sum();
        assert_eq!(USUAL.len(), written);
        for of in Shortcut::ALL {
            assert_eq!(Shortcut::of(of.id()), Some(of));
            for (_, when) in of.usual().iter().filter(|it| !it.1.is_empty()) {
                let when: When = when.parse().unwrap();
                assert!(when.unknown().is_empty(), "{when}");
            }
        }
    }

    #[test]
    fn rules_are_changed_and_put_back() {
        let mut all = Shortcuts::default();
        let usual: Vec<_> = all.all().filter(|it| it.of == Shortcut::NewThread).cloned().collect();
        assert_eq!(usual.len(), 2);

        // The other keys of the same command stay.
        let new = rule(Shortcut::NewThread, "f7", "");
        all.put(new.clone(), Some(&usual[0]));
        let now: Vec<_> = all.all().filter(|it| it.of == Shortcut::NewThread).cloned().collect();
        assert_eq!(now, [new.clone(), usual[1].clone()]);
        assert!(!Shortcuts::is_usual(&new));
        assert_eq!(all.usual(&new), Some(&usual[0]));

        // And back.
        all.put(usual[0].clone(), Some(&new));
        assert!(all.is_empty());

        // Without keys it can still be found, and does nothing.
        let settle = all.all().find(|it| it.of == Shortcut::Settle).unwrap().clone();
        all.put(settle.off(), Some(&settle));
        assert_eq!(all.keys(Shortcut::Settle), None);
        assert_eq!(all.usual(&settle.off()), Some(&settle));

        // A further one is taken out again.
        let further = rule(Shortcut::Palette, "f8", "");
        all.put(further.clone(), None);
        assert_eq!(all.all().filter(|it| it.of == Shortcut::Palette).count(), 2);
        all.remove(&further);
        assert_eq!(all.all().filter(|it| it.of == Shortcut::Palette).count(), 1);
    }

    #[test]
    fn keys_that_mean_two_things_are_told() {
        let all = Shortcuts::default();
        assert_eq!(all.conflicts(&rule(Shortcut::Settle, "mod+k", ""), None), [Shortcut::Palette]);
        assert_eq!(
            all.conflicts(&rule(Shortcut::Settle, "mod+k", "!terminalFocus"), None),
            [Shortcut::Palette]
        );
        assert_eq!(all.conflicts(&rule(Shortcut::Settle, "mod+k", "terminalFocus"), None), []);
        assert_eq!(all.conflicts(&rule(Shortcut::Settle, "mod+k", "false"), None), []);
    }

    #[test]
    fn the_file_keeps_what_it_does_not_know() {
        let file = r#"[{"key":"f9","command":"chat.new"},{"key":"mod+q","command":"new.thing","when":"a"}]"#;
        let read: Shortcuts = serde_json::from_str(file).unwrap();
        assert_eq!(read.all().filter(|it| it.of == Shortcut::NewThread).count(), 1);
        let written = serde_json::to_value(&read).unwrap();
        assert_eq!(written, serde_json::from_str::<Value>(file).unwrap());
        // Keys and names as another program writes them.
        let read: Shortcuts =
            serde_json::from_str(r#"[{"key":"mod+shift+arrowup","command":"thread.pin","when":" "}]"#)
                .unwrap();
        assert_eq!(read.own, [rule(Shortcut::Pin, "mod+shift+up", "")]);
    }

    #[test]
    fn what_was_kept_before_is_still_known() {
        let read: Shortcuts = serde_json::from_str(
            r#"{"terminal":"none","settle":"mod+shift+x","new_thread":"mod+n, mod+shift+o"}"#,
        )
        .unwrap();
        assert_eq!(read.keys(Shortcut::Terminal), None);
        assert_eq!(read.keys(Shortcut::Settle), Some("mod+shift+x".parse().unwrap()));
        assert!(!read.is_changed(Shortcut::NewThread));
    }
}
