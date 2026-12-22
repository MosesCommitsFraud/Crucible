//! Skills that a message names with a dollar sign, as in `$release-notes`.

use std::ops::Range;

use crate::Skill;

/// Where `text` names one of the `known`, in the order of the text.
pub fn skills_in<'a>(text: &str, known: &'a [Skill]) -> Vec<(Range<usize>, &'a Skill)> {
    let signs = text.match_indices('$').filter_map(|(at, _)| {
        // Emphasis may surround it.
        let before = text[..at].trim_end_matches(['*', '~']).chars().next_back();
        let name = &text[at + 1..];
        let end = name.find(|it: char| !(it.is_ascii_alphanumeric() || "_-:".contains(it)));
        let name = name[..end.unwrap_or(name.len())].trim_end_matches(':');
        let end = at + 1 + name.len();
        let goes_on = text[end..].chars().next().is_some_and(char::is_alphanumeric);
        if goes_on || !before.is_none_or(char::is_whitespace) {
            return None;
        }
        let skill = known.iter().find(|it| it.source.is_some() && it.name == name)?;
        Some((at..end, skill))
    });
    signs.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SkillSource;

    #[test]
    fn a_dollar_sign_names_a_skill_the_agent_knows() {
        let skill = |name: &str, source| Skill {
            name: name.into(),
            detail: String::new(),
            text: format!("/{name}"),
            switched_off: false,
            source,
        };
        let known = [
            skill("notes", Some(SkillSource::Personal)),
            skill("app:release-notes", Some(SkillSource::App)),
            skill("spec_2", Some(SkillSource::Other)),
            skill("init", None),
        ];
        let named = |text: &str| {
            let found = skills_in(text, &known);
            found.into_iter().map(|(at, it)| (text[at].to_owned(), it.name.clone())).collect::<Vec<_>>()
        };
        let both = [("$notes".to_owned(), "notes".to_owned())];
        assert_eq!(named("$notes"), both);
        assert_eq!(named("Use **$notes**, please"), both);
        assert_eq!(named("with $notes: all of it"), both);
        assert_eq!(named("$app:release-notes and $notes").len(), 2);
        for text in ["US$notes", "$notesé", "$init", "$other", "$", "$ notes"] {
            assert!(named(text).is_empty(), "{text}");
        }
    }
}
