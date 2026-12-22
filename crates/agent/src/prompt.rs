use std::path::Path;

use anyhow::{Context, Result};
use crucible_proto::{Attachment, Blob, Skill, skills_in};

/// A message as a provider gets it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prompt {
    /// Also names the attached files. Agents read those on their own.
    pub text: String,
    pub images: Vec<Image>,
    /// Where the last skill begins that it calls after other words.
    pub calls: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub path: String,
    pub media: &'static str,
    pub data: Blob,
}

impl Prompt {
    /// Reads the images.
    pub fn new(text: &str, attachments: &[Attachment]) -> Result<Self> {
        let mut prompt = Self::from(text);
        let mut files = attachments.iter().filter(|it| !it.image).peekable();
        if files.peek().is_some() {
            let start = if text.trim().is_empty() { "" } else { "\n\n" };
            prompt.text = format!("{}{start}Attached files:", prompt.text);
            for file in files {
                prompt.text = format!("{}\n{}", prompt.text, file.path);
            }
        }
        for image in attachments.iter().filter(|it| it.image) {
            let bytes = std::fs::read(Path::new(&image.path))
                .with_context(|| format!("the image {} is gone", image.name))?;
            let media = media(&bytes).with_context(|| format!("{} is not an image", image.name))?;
            prompt.images.push(Image { path: image.path.clone(), media, data: Blob(bytes) });
        }
        Ok(prompt)
    }

    /// Calls the skills that it names the way their agent wants them called.
    #[must_use]
    pub fn call(mut self, known: &[Skill]) -> Self {
        let (mut text, mut end) = (String::new(), 0);
        for (at, skill) in skills_in(&self.text, known) {
            text.push_str(&self.text[end..at.start]);
            let later = !text.trim().is_empty() && skill.text.starts_with('/');
            self.calls = later.then_some(text.len());
            text.push_str(&skill.text);
            // A command ends at the first space.
            let after = self.text[at.end..].chars().next();
            if skill.text.starts_with('/') && after.is_some_and(|it| !it.is_whitespace()) {
                text.push(' ');
            }
            end = at.end;
        }
        text.push_str(&self.text[end..]);
        self.text = text;
        self
    }

    pub fn join(prompts: Vec<Self>) -> Self {
        let mut all = Self::default();
        for prompt in prompts {
            if !prompt.text.is_empty() {
                let start = if all.text.is_empty() { "" } else { "\n\n" };
                all.text.push_str(start);
                all.calls = prompt.calls.map(|it| it + all.text.len()).or(all.calls);
                all.text.push_str(&prompt.text);
            }
            all.images.extend(prompt.images);
        }
        all
    }
}

impl From<&str> for Prompt {
    fn from(text: &str) -> Self {
        Self { text: text.to_owned(), ..Self::default() }
    }
}

/// What kind of image this is, if it is one that every provider takes.
pub fn media(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crucible_proto::SkillSource;

    use super::*;

    fn file(path: &str, image: bool) -> Attachment {
        Attachment { name: "it".into(), path: path.into(), image }
    }

    #[test]
    fn files_are_named_and_images_are_read() {
        let files = [file("/a b", false), file("/c", false)];
        assert_eq!(Prompt::new("look", &files).unwrap().text, "look\n\nAttached files:\n/a b\n/c");
        assert_eq!(Prompt::new("", &files[..1]).unwrap().text, "Attached files:\n/a b");
        assert_eq!(Prompt::new("look", &[]).unwrap(), "look".into());
        let error = Prompt::new("look", &[file("/does/not/exist", true)]).unwrap_err();
        assert_eq!(error.to_string(), "the image it is gone");
    }

    #[test]
    fn skills_are_called_the_way_their_agent_wants() {
        let skill = |name: &str, sign: char| Skill {
            name: name.into(),
            detail: String::new(),
            text: format!("{sign}{name}"),
            switched_off: false,
            source: Some(SkillSource::Personal),
        };
        let slashes = [skill("notes", '/'), skill("review", '/')];
        let called = |text: &str| {
            let prompt = Prompt::from(text).call(&slashes);
            (prompt.text, prompt.calls)
        };
        assert_eq!(called("$notes for 1.0"), ("/notes for 1.0".into(), None));
        assert_eq!(called("$notes, please"), ("/notes , please".into(), None));
        let both = "Use /review and then /notes for 1.0";
        assert_eq!(called("Use $review and then $notes for 1.0"), (both.into(), both.find("/notes")));
        assert_eq!(called("It costs $20"), ("It costs $20".into(), None));
        // This one reads the sign itself.
        let text = "Use $notes, please";
        assert_eq!(Prompt::from(text).call(&[skill("notes", '$')]), text.into());

        let all = Prompt::join(vec!["one".into(), Prompt::from("use $notes").call(&slashes)]);
        assert_eq!(all.text[all.calls.unwrap()..], *"/notes");
    }

    #[test]
    fn several_messages_become_one() {
        let image = Image { path: "/i".into(), media: "image/png", data: Blob(vec![1]) };
        let second = Prompt { images: vec![image.clone()], ..Prompt::default() };
        let all = Prompt::join(vec!["one".into(), second, "two".into()]);
        assert_eq!(all, Prompt { text: "one\n\ntwo".into(), images: vec![image], calls: None });
    }
}
