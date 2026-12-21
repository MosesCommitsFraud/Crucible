//! What the branch of a new thread is called.

use crucible_proto::ThreadId;

/// The most of a message that goes into the name.
const LENGTH: usize = 40;

/// Says what the thread is about, and is never the name of another thread's branch.
pub fn name(message: &str, thread: ThreadId) -> String {
    let line = message.trim().lines().next().unwrap_or_default().to_lowercase();
    let mut words = String::new();
    for letter in line.chars() {
        match letter {
            'ä' => words.push_str("ae"),
            'ö' => words.push_str("oe"),
            'ü' => words.push_str("ue"),
            'ß' => words.push_str("ss"),
            'a'..='z' | '0'..='9' => words.push(letter),
            _ if words.is_empty() || words.ends_with('-') => {}
            _ => words.push('-'),
        }
    }
    if words.len() > LENGTH {
        // Cut between words, unless there is only one.
        let end = words[..=LENGTH].rfind('-').unwrap_or(LENGTH);
        words.truncate(end);
    }
    let id = thread.to_string();
    let words = words.trim_end_matches('-');
    let gap = if words.is_empty() { "" } else { "-" };
    // The end of an id is random, its start is the time.
    format!("crucible/{words}{gap}{}", &id[id.len() - 6..])
}

/// The issue a branch was started for, by its name from [`name`].
pub fn issue(branch: &str) -> Option<u64> {
    let rest = branch.strip_prefix("crucible/issue-")?;
    let digits = rest.split('-').next()?;
    digits.parse().ok().filter(|_| rest.len() > digits.len())
}
