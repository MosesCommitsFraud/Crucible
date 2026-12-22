//! Keys that were pasted into a message. In their place it names a file that only the user can read, so that the
//! agent can use one without it ever being said. How keys look and the words for the agent are those of T3 Code, see
//! THIRD_PARTY_NOTICES.md.

use std::ops::Range;

/// The longest key that is looked for, with its name.
const LONGEST: usize = 512;
/// The longest that is kept.
pub const LONGEST_KEY: usize = 4096;
const LONGEST_NAME: usize = 64;

/// Build tools give variables that begin like this to everyone who opens the page.
const PUBLIC: [&str; 9] = [
    "NEXT_PUBLIC_",
    "NUXT_PUBLIC_",
    "EXPO_PUBLIC_",
    "PUBLIC_",
    "VITE_",
    "REACT_APP_",
    "VUE_APP_",
    "GATSBY_",
    "STORYBOOK_",
];

const OPEN: &str = " (saved in `";
const CLOSE: &str = "`; read it inside commands and never print it)";

/// A key in what was pasted.
#[derive(Clone, PartialEq, Eq)]
pub struct FoundKey {
    /// The one it was pasted with, or the usual one for its kind.
    pub name: String,
    pub value: String,
    /// The whole line, as it was.
    pub line: String,
}

/// One that is kept in a file, as a message names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptKey {
    pub name: String,
    pub file: String,
}

impl KeptKey {
    /// What the agent gets.
    pub fn written(&self) -> String {
        format!("{}{OPEN}{}{CLOSE}", self.name, self.file)
    }
}

fn is_name(name: &str) -> bool {
    let letter = |it: char| it.is_ascii_alphanumeric() || it == '_';
    (1..=LONGEST_NAME).contains(&name.len())
        && !name.starts_with(|it: char| it.is_ascii_digit())
        && name.chars().all(letter)
}

/// Whether a key can be called this. A key itself is no name.
pub fn is_key_name(name: &str) -> bool {
    is_name(name) && key_in(name).is_none()
}

/// The keys that a text names, and where.
pub fn kept_keys_in(text: &str) -> Vec<(Range<usize>, KeptKey)> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(open) = text[from..].find(OPEN).map(|it| from + it) {
        let begins = open + OPEN.len();
        let name = text[from..open].rsplit(|it: char| !it.is_ascii_alphanumeric() && it != '_').next();
        let name = name.unwrap_or_default();
        let file = text[begins..].split(['`', '\r', '\n']).next().unwrap_or_default();
        let end = begins + file.len();
        from = begins;
        if is_name(name) && is_kept(file) && text[end..].starts_with(CLOSE) {
            from = end + CLOSE.len();
            found.push((open - name.len()..from, KeptKey { name: name.into(), file: file.into() }));
        }
    }
    found
}

/// The text for where little of it is shown, with the keys by their names alone.
pub fn with_key_names(text: &str) -> String {
    let mut said = text.to_owned();
    for (range, key) in kept_keys_in(text).into_iter().rev() {
        said.replace_range(range, &key.name);
    }
    said
}

/// Whether the daemon keeps keys in files like this.
fn is_kept(file: &str) -> bool {
    let mut parts = file.rsplit(['/', '\\']);
    let id = parts.next().unwrap_or_default();
    id.len() == 32
        && id.bytes().all(|it| matches!(it, b'0'..=b'9' | b'a'..=b'f'))
        && (parts.next(), parts.next()) == (Some("files"), Some("secrets"))
        && parts.next().is_some()
}

/// The keys in what was pasted, and what is left without their lines. `None` if there are none.
pub fn keys_in(pasted: &str) -> Option<(Vec<FoundKey>, String)> {
    let (mut keys, mut rest) = (Vec::new(), String::new());
    for line in pasted.split_inclusive('\n') {
        match key_in(line) {
            Some(key) => keys.push(key),
            None => rest.push_str(line),
        }
    }
    if rest.trim().is_empty() {
        rest.clear();
    }
    (!keys.is_empty()).then_some((keys, rest))
}

/// The key that a line consists of, be it alone or as `NAME=key`.
pub fn key_in(line: &str) -> Option<FoundKey> {
    let bare = line.trim();
    if bare.is_empty() || bare.len() > LONGEST {
        return None;
    }
    let (name, value) = match assigned(bare) {
        Some((name, value)) => (Some(name), value),
        None => (None, bare),
    };
    let upper = name.unwrap_or_default().to_ascii_uppercase();
    if PUBLIC.iter().any(|it| upper.starts_with(it)) {
        return None;
    }
    let name = kind(value).map(|usual| name.unwrap_or(usual))?;
    let line = line.trim_end_matches(['\r', '\n']);
    Some(FoundKey { name: name.to_owned(), value: value.to_owned(), line: line.to_owned() })
}

/// The name and the value of `export NAME="value" # why`, of which only the middle has to be there.
fn assigned(line: &str) -> Option<(&str, &str)> {
    let blank = [' ', '\t'];
    let after = line.strip_prefix("export").filter(|it| it.starts_with(blank));
    let (name, value) = after.unwrap_or(line).trim_start_matches(blank).split_once('=')?;
    let (name, value) = (name.trim_end_matches(blank), value.trim_start_matches(blank));
    let quote = value.chars().next().filter(|it| matches!(it, '"' | '\''));
    let (value, rest) = match quote {
        Some(quote) => value[1..].split_once(quote)?,
        None => value.split_at(value.find(|it: char| it.is_whitespace() || it == '#').unwrap_or(value.len())),
    };
    let rest = rest.trim_start_matches(blank);
    let fine = !value.is_empty() && !value.contains(|it: char| it.is_whitespace() || "\"'#".contains(it));
    (is_name(name) && fine && (rest.is_empty() || rest.starts_with('#'))).then_some((name, value))
}

/// Letters and digits, and those in `more`.
fn made_of(it: &str, more: &str) -> bool {
    it.chars().all(|it| it.is_ascii_alphanumeric() || more.contains(it))
}

/// Almost no name and no title has letters of both kinds, two large ones in a row and a digit.
fn is_random(it: &str) -> bool {
    let small = it.bytes().any(|it| it.is_ascii_lowercase());
    let digit = it.bytes().any(|it| it.is_ascii_digit());
    small && digit && has_two_large(it)
}

fn has_two_large(it: &str) -> bool {
    it.as_bytes().windows(2).any(|it| it.iter().all(u8::is_ascii_uppercase))
}

/// What a key is usually called. Only the shapes that are documented count, for everything else that is pasted has to
/// arrive as it is.
fn kind(key: &str) -> Option<&'static str> {
    /// The beginning, what else may stand in the rest besides letters and digits, and how long the rest is.
    type Shape = (&'static str, &'static [&'static str], &'static str, (usize, usize));
    const SHAPES: [Shape; 13] = [
        ("CLAUDE_CODE_OAUTH_TOKEN", &["sk-ant-oat01-"], "_-", (80, 120)),
        ("GITHUB_TOKEN", &["ghp_", "gho_", "ghu_", "ghs_", "ghr_"], "", (36, 36)),
        ("GOOGLE_API_KEY", &["AIza"], "_-", (35, 35)),
        ("GROQ_API_KEY", &["gsk_"], "", (52, 52)),
        ("XAI_API_KEY", &["xai-"], "", (80, 80)),
        ("PERPLEXITY_API_KEY", &["pplx-"], "", (48, 48)),
        ("REPLICATE_API_TOKEN", &["r8_"], "", (37, 37)),
        ("STRIPE_SECRET_KEY", &["sk_live_", "sk_test_", "rk_live_", "rk_test_"], "", (24, 247)),
        ("NPM_TOKEN", &["npm_"], "", (36, 36)),
        ("LINEAR_API_KEY", &["lin_api_"], "", (40, 40)),
        // Those below have more to them, which is looked at apart.
        ("ANTHROPIC_API_KEY", &["sk-ant-api03-", "sk-ant-admin01-"], "_-", (95, 95)),
        ("GITHUB_TOKEN", &["github_pat_"], "_", (82, 82)),
        ("SENDGRID_API_KEY", &["SG."], "._-", (66, 66)),
    ];
    for (name, begins, more, (least, most)) in SHAPES {
        let Some(rest) = begins.iter().find_map(|it| key.strip_prefix(it)) else { continue };
        let more_to_it = match begins[0] {
            "sk-ant-api03-" => rest.ends_with("AA") && is_random(&rest[..rest.len() - 2]),
            "github_pat_" => rest.find('_') == Some(22) && rest.matches('_').count() == 1,
            "SG." => rest.find('.') == Some(22) && rest.matches('.').count() == 1,
            _ => true,
        };
        let long = (least..=most).contains(&rest.len());
        return (long && made_of(rest, more) && more_to_it && is_random(rest)).then_some(name);
    }
    if let Some(rest) = key.strip_prefix("sk-or-v1-") {
        let hex = rest.bytes().all(|it| matches!(it, b'0'..=b'9' | b'a'..=b'f'));
        return (rest.len() == 64 && hex).then_some("OPENROUTER_API_KEY");
    }
    if let Some(rest) = key.strip_prefix("hf_") {
        let letters = rest.len() == 34 && rest.bytes().all(|it| it.is_ascii_alphabetic());
        let mixed = has_two_large(rest) && rest.bytes().any(|it| it.is_ascii_lowercase());
        return (letters && mixed).then_some("HF_TOKEN");
    }
    if let Some(rest) = key.strip_prefix("xoxb-").or_else(|| key.strip_prefix("xoxp-")) {
        return is_slack(rest).then_some("SLACK_TOKEN");
    }
    is_openai(key.strip_prefix("sk-")?).then_some("OPENAI_API_KEY")
}

/// Two or three numbers and what is secret.
fn is_slack(rest: &str) -> bool {
    let mut parts = rest.split('-').rev();
    let secret = parts.next().unwrap_or_default();
    let numbers: Vec<&str> = parts.collect();
    let number = |it: &&str| it.len() >= 6 && it.bytes().all(|it| it.is_ascii_digit());
    (24..=64).contains(&secret.len())
        && made_of(secret, "")
        && (2..=3).contains(&numbers.len())
        && numbers.iter().all(number)
}

/// All of theirs have the same letters in the middle.
fn is_openai(rest: &str) -> bool {
    const MIDDLE: &str = "T3BlbkFJ";
    let longer = ["proj-", "svcacct-", "admin-"].iter().find_map(|it| rest.strip_prefix(it));
    let (rest, more, lengths): (_, _, &[usize]) = match longer {
        Some(rest) => (rest, "_-", &[74, 58]),
        None => (rest, "", &[20]),
    };
    let Some((left, right)) = rest.split_once(MIDDLE) else { return false };
    let part = |it: &str| lengths.contains(&it.len()) && made_of(it, more);
    part(left) && part(right) && is_random(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Put together here, so that nobody takes it for a real one.
    fn random(length: usize) -> String {
        "aB3dEF6h".chars().cycle().take(length).collect()
    }

    #[test]
    fn a_key_is_known_by_its_shape() {
        let middle = "T3BlbkFJ";
        for (key, name) in [
            (format!("sk-or-v1-{}", "0a".repeat(32)), "OPENROUTER_API_KEY"),
            (format!("sk-ant-api03-{}AA", random(93)), "ANTHROPIC_API_KEY"),
            (format!("sk-ant-oat01-{}", random(95)), "CLAUDE_CODE_OAUTH_TOKEN"),
            (format!("sk-proj-{}{middle}{}", random(74), random(74)), "OPENAI_API_KEY"),
            (format!("sk-{}{middle}{}", random(20), random(20)), "OPENAI_API_KEY"),
            (format!("ghp_{}", random(36)), "GITHUB_TOKEN"),
            (format!("github_pat_{}_{}", random(22), random(59)), "GITHUB_TOKEN"),
            (format!("AIza{}", random(35)), "GOOGLE_API_KEY"),
            (format!("hf_{}", "abCDefgh".chars().cycle().take(34).collect::<String>()), "HF_TOKEN"),
            (format!("sk_live_{}", random(24)), "STRIPE_SECRET_KEY"),
            (format!("SG.{}.{}", random(22), random(43)), "SENDGRID_API_KEY"),
            (format!("xoxb-{}-{}-{}", "1".repeat(11), "2".repeat(12), random(24)), "SLACK_TOKEN"),
        ] {
            let found = key_in(&format!("  {key}\n")).map(|it| (it.name, it.value));
            assert_eq!(found, Some((name.to_owned(), key.clone())), "{key}");
            assert!(key_in(&key[..key.len() - 1]).is_none() || name == "CLAUDE_CODE_OAUTH_TOKEN", "{key}");
            assert!(!is_key_name(&key));
        }
    }

    #[test]
    fn what_only_looks_like_a_key_stays_in_the_message() {
        for line in [
            String::new(),
            "Look at src/main.rs".into(),
            "sk-learn-is-a-library-for-python".into(),
            format!("ghp_{}", "a".repeat(36)),
            format!("Here is ghp_{}", random(36)),
            format!("NEXT_PUBLIC_KEY=AIza{}", random(35)),
            format!("sk-ant-api03-{}", random(95)),
            "sk-ant-api03-ü".into(),
            "NAME=\"".into(),
        ] {
            assert!(key_in(&line).is_none(), "{line}");
        }
    }

    #[test]
    fn a_line_of_a_file_with_variables_keeps_its_name() {
        let key = format!("ghp_{}", random(36));
        for line in [
            format!("MY_TOKEN={key}"),
            format!("export MY_TOKEN = \"{key}\" # mine"),
            format!("MY_TOKEN='{key}'\r\n"),
        ] {
            let found = key_in(&line).expect("it is a key");
            assert_eq!((found.name.as_str(), &found.value), ("MY_TOKEN", &key), "{line}");
        }
        let (keys, rest) = keys_in(&format!("PORT=80\nMY_TOKEN={key}\nHOST=a\n")).expect("there is one");
        assert_eq!((keys.len(), rest.as_str()), (1, "PORT=80\nHOST=a\n"));
        assert_eq!(keys_in(&format!("\n{key}\n")).map(|it| it.1), Some(String::new()));
        assert!(keys_in("PORT=80\n").is_none());
    }

    #[test]
    fn a_kept_key_is_read_as_it_was_written() {
        for folder in ["/srv/crucible", "C:\\Users\\A b\\crucible"] {
            let line = if folder.starts_with('/') { '/' } else { '\\' };
            let file = format!("{folder}{line}secrets{line}files{line}{}", "0f".repeat(16));
            let kept = KeptKey { name: "MY_TOKEN".into(), file };
            let text = format!("Use {} and (saved in `x`) too", kept.written());
            assert_eq!(with_key_names(&text), "Use MY_TOKEN and (saved in `x`) too");
            assert_eq!(kept_keys_in(&text), [(4..4 + kept.written().len(), kept)]);
        }
        let foreign = KeptKey { name: "MY_TOKEN".into(), file: "/etc/passwd".into() };
        assert!(kept_keys_in(&foreign.written()).is_empty());
    }

    #[test]
    fn a_name_is_free_and_none_too_long() {
        assert!(!is_key_name("2ND") && !is_key_name("MY-KEY") && !is_key_name(""));
    }
}
