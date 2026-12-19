use std::path::Path;

use anyhow::{Context, Result};
use crucible_proto::{Attachment, Blob};

/// A message as a provider gets it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prompt {
    /// Also names the attached files. Agents read those on their own.
    pub text: String,
    pub images: Vec<Image>,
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

    pub fn join(prompts: Vec<Self>) -> Self {
        let (mut texts, mut images) = (Vec::new(), Vec::new());
        for prompt in prompts {
            texts.extend((!prompt.text.is_empty()).then_some(prompt.text));
            images.extend(prompt.images);
        }
        Self { text: texts.join("\n\n"), images }
    }
}

impl From<&str> for Prompt {
    fn from(text: &str) -> Self {
        Self { text: text.to_owned(), images: Vec::new() }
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
    fn several_messages_become_one() {
        let image = Image { path: "/i".into(), media: "image/png", data: Blob(vec![1]) };
        let second = Prompt { text: String::new(), images: vec![image.clone()] };
        let all = Prompt::join(vec!["one".into(), second, "two".into()]);
        assert_eq!(all, Prompt { text: "one\n\ntwo".into(), images: vec![image] });
    }
}
