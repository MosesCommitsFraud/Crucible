//! Services with models that only write: they answer one question at a time and run no agent.

use serde::{Deserialize, Serialize};

use crate::model::{Account, AccountSetup, Capabilities, Model};

/// How such a service is asked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GeneratorKind {
    /// As OpenAI does it, and most others after it.
    #[default]
    OpenAi,
    Anthropic,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Generator {
    /// No account has the same. The daemon gives it one if it is empty.
    pub id: String,
    pub kind: GeneratorKind,
    /// What the user calls it, or empty.
    pub name: String,
    /// Without what is asked for, such as `https://api.openai.com/v1`.
    pub url: String,
    /// It never leaves the daemon. An empty one from a window leaves the one that is there, for the same address.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub key: String,
    /// Where the key is read from instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_from: Option<crate::SecretReference>,
    pub has_key: bool,
    pub off: bool,
    /// Those it had when it was last asked.
    pub models: Vec<Model>,
}

/// The services everybody knows, with their address and what tells them apart.
pub const KNOWN_GENERATORS: [(&str, &str, GeneratorKind, &str); 3] = [
    ("openai", "OpenAI", GeneratorKind::OpenAi, "https://api.openai.com/v1"),
    ("openrouter", "OpenRouter", GeneratorKind::OpenAi, "https://openrouter.ai/api/v1"),
    ("anthropic", "Anthropic", GeneratorKind::Anthropic, "https://api.anthropic.com/v1"),
];

/// Any other that is asked as OpenAI is.
pub const OTHER_GENERATOR: &str = "openai-compatible";

impl Generator {
    fn known(&self) -> Option<&'static (&'static str, &'static str, GeneratorKind, &'static str)> {
        let url = self.url.trim_end_matches('/');
        KNOWN_GENERATORS.iter().find(|it| it.2 == self.kind && it.3 == url)
    }

    /// The server with its port.
    pub fn host(&self) -> &str {
        let rest = self.url.split_once("://").map_or(self.url.as_str(), |it| it.1);
        rest.split('/').next().unwrap_or_default()
    }

    pub fn called(&self) -> &str {
        match (self.name.is_empty(), self.known()) {
            (false, _) => &self.name,
            (_, Some(known)) => known.1,
            _ => self.host(),
        }
    }

    /// Which logo it has.
    pub fn brand(&self) -> &'static str {
        if self.kind == GeneratorKind::Anthropic {
            return "anthropic";
        }
        let (name, port) = self.host().split_once(':').unwrap_or((self.host(), ""));
        match name {
            _ if name == "openrouter.ai" || name.ends_with(".openrouter.ai") => "openrouter",
            "api.openai.com" => "openai",
            _ if port == "11434" || name.contains("ollama") => "ollama",
            _ => OTHER_GENERATOR,
        }
    }

    /// The same as something one can choose a model of. It can do nothing but write.
    pub fn account(&self) -> Account {
        let setup = AccountSetup { off: self.off, ..AccountSetup::default() };
        Account {
            id: self.id.clone(),
            name: self.called().to_owned(),
            provider: self.brand().to_owned(),
            setup: Some(Box::new(setup)),
            capabilities: Capabilities { writes: true, ..Capabilities::default() },
            models: self.models.clone(),
            ..Account::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_service_is_known_by_its_address() {
        let of = |kind, url: &str| Generator { kind, url: url.into(), ..Generator::default() };
        for (brand, name, kind, url) in KNOWN_GENERATORS {
            let it = of(kind, url);
            assert_eq!((it.brand(), it.called()), (brand, name));
        }
        let ollama = of(GeneratorKind::OpenAi, "http://localhost:11434/v1");
        assert_eq!((ollama.brand(), ollama.called()), ("ollama", "localhost:11434"));
        let own = Generator { name: "Mine".into(), ..of(GeneratorKind::OpenAi, "http://localhost:1234/v1") };
        assert_eq!((own.brand(), own.called()), (OTHER_GENERATOR, "Mine"));
    }
}
