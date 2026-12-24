//! Leaves out what is only said while thinking. The words are those of T3 Code, see THIRD_PARTY_NOTICES.md.

const ALWAYS: [&str; 13] =
    ["uh", "uhm", "umm", "uhh", "uhhh", "ehh", "ehm", "ahm", "hmm", "hm", "mmm", "хм", "ммм"];

fn of_language(language: Option<&str>) -> &'static [&'static str] {
    match language {
        Some("en") => &["um", "ah", "eh"],
        Some("de") => &["äh", "ähm"],
        Some("fr") => &["euh"],
        Some("pl") => &["yyy", "yyyy", "eee", "eeee"],
        _ => &[],
    }
}

pub fn without(text: &str, language: Option<&str>) -> String {
    let more = of_language(language);
    let mut words: Vec<String> = Vec::new();
    // A filler with a capital letter began a sentence, which now begins with the next word.
    let mut capital = false;
    for word in text.split_whitespace() {
        let core = word.trim_end_matches(|it: char| ends(it) || it == ',');
        let lower = core.to_lowercase();
        if !ALWAYS.contains(&lower.as_str()) && !more.contains(&lower.as_str()) {
            words.push(if std::mem::take(&mut capital) { capitalised(word) } else { word.to_owned() });
            continue;
        }
        let mark = &word[core.len()..];
        if mark.chars().any(ends) {
            capital = false;
            if let Some(last) = words.last_mut().filter(|it| !it.ends_with(ends)) {
                last.truncate(last.trim_end_matches(',').len());
                last.push_str(mark.trim_matches(','));
            }
        } else {
            capital |=
                core.starts_with(char::is_uppercase) && words.last().is_none_or(|it| it.ends_with(ends));
        }
    }
    words.join(" ")
}

fn ends(mark: char) -> bool {
    matches!(mark, '.' | '?' | '!' | '…' | ':' | ';' | '。' | '？' | '！')
}

fn capitalised(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fillers_go_and_sentences_stay_whole() {
        for (language, said, kept) in [
            ("en", "Um, so this is, uh, a test.", "So this is, a test."),
            ("de", "Ähm, das ist äh gut, hm.", "Das ist gut."),
            ("de", "Das ist gut. Hmm. Nein.", "Das ist gut. Nein."),
            ("de", "Wir gehen um acht.", "Wir gehen um acht."),
            ("en", "Open hmm.ai now", "Open hmm.ai now"),
            ("en", "Uh.", ""),
        ] {
            assert_eq!(without(said, Some(language)), kept);
        }
        assert_eq!(without("um eins", None), "um eins");
    }
}
