//! MCP servers set up in Crucible: for all projects or one, and given to every agent with its session. The agents' own
//! settings stay as they are; what stands there can be taken over. The page is in the settings.

pub mod signing;
pub mod troubles;

use std::collections::{HashMap, HashSet};

use crucible_proto::{Call, Failure, McpClient, McpFound, McpSetup, ProjectId};
use rune::TextEdit;
use rune_kit::MenuState;

use crate::agents::care::Row;
use crate::app::App;

/// Longer names are refused by some agents.
const LONGEST: usize = 48;

/// Which one is meant: its name, and the project it is for if it is for one alone.
pub type Which = (String, Option<ProjectId>);

#[derive(Default)]
pub struct Mcp {
    /// What is set up, once the daemon said it.
    pub list: Option<Vec<McpSetup>>,
    /// What the agents have in their own settings, once the daemon has read them.
    pub found: Option<Result<Vec<McpFound>, Failure>>,
    /// The agent whose servers are shown alone.
    pub from: Option<String>,
    pub menus: HashMap<Which, MenuState>,
    pub removing: Option<Which>,
    /// Asked to go, and not answered yet.
    going: Option<String>,
    pub form: Option<Form>,
    pub failed: Option<Failure>,
    pub signs: signing::Signs,
    pub troubles: troubles::Troubles,
}

#[derive(Default)]
pub enum Way {
    #[default]
    New,
    Edit,
    /// From the settings of an agent, with what is left behind there.
    Import(Vec<String>),
}

#[derive(Default)]
pub struct Form {
    pub way: Way,
    pub project: Option<ProjectId>,
    pub name: TextEdit,
    /// Reached at an address, and not started as a program.
    pub http: bool,
    pub command: TextEdit,
    /// One in each line.
    pub args: TextEdit,
    pub url: TextEdit,
    pub rows: Vec<Row>,
    pub client: Client,
    /// What it was before.
    old: McpSetup,
    /// Whether what is wrong is said.
    pub tried: bool,
    /// Whether the daemon has not answered yet.
    pub asking: bool,
    pub failed: Option<Failure>,
}

/// Who Crucible is where it cannot introduce itself.
#[derive(Default)]
pub struct Client {
    /// The user registered it.
    pub own: bool,
    pub id: TextEdit,
    pub secret: TextEdit,
    /// The daemon has a secret that is not told.
    pub kept: bool,
    pub issuer: TextEdit,
    pub tokens: TextEdit,
}

impl Client {
    fn of(known: Option<&McpClient>) -> Self {
        let Some(known) = known else { return Self::default() };
        Self {
            own: true,
            id: TextEdit::new(known.id.clone()),
            secret: TextEdit::default(),
            kept: known.kept,
            issuer: TextEdit::new(known.issuer.clone()),
            tokens: TextEdit::new(known.tokens.clone()),
        }
    }

    fn said(&self) -> McpClient {
        let of = |it: &TextEdit| it.text.trim().to_owned();
        McpClient {
            id: of(&self.id),
            secret: of(&self.secret),
            kept: self.kept,
            issuer: of(&self.issuer),
            tokens: of(&self.tokens),
        }
    }
}

/// Whether it can be the address of a server.
fn is_address(url: &str) -> bool {
    let host = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"));
    host.is_some_and(|it| !it.is_empty() && !it.starts_with('/') && !it.contains(' '))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrong {
    Client,
    Issuer,
    Tokens,
    Name,
    Taken,
    Command,
    NoAddress,
    Address,
    RowName(usize),
    RowTwice(usize),
    RowValue(usize),
}

impl Form {
    fn of(way: Way, project: Option<ProjectId>, server: McpSetup) -> Self {
        let edits = matches!(way, Way::Edit);
        let http = server.url.is_some();
        let rows = if http { &server.headers } else { &server.env };
        let rows = rows.iter().map(|(name, value)| {
            let secret = server.secrets.contains(name);
            let (name, value) = (TextEdit::new(name.clone()), TextEdit::new(value.clone()));
            Row { name, value, secret, kept: secret && edits, ..Row::default() }
        });
        Self {
            rows: rows.collect(),
            way,
            project,
            http,
            name: TextEdit::new(server.name.clone()),
            command: TextEdit::new(server.command.clone()),
            args: TextEdit::new(server.args.join("\n")),
            url: TextEdit::new(server.url.clone().unwrap_or_default()),
            client: Client::of(server.client.as_ref()),
            old: server,
            ..Self::default()
        }
    }

    /// The name it had when the dialog opened.
    pub fn begun_as(&self) -> &str {
        &self.old.name
    }

    /// The first thing that keeps it from being set up.
    pub fn wrong(&self, taken: &HashSet<&str>) -> Option<Wrong> {
        let name = self.name.text.trim();
        if !matches!(self.way, Way::Edit) {
            let letters = name
                .chars()
                .all(|it| it.is_ascii_lowercase() || it.is_ascii_digit() || it == '-' || it == '_');
            let begins = name.starts_with(|it: char| it.is_ascii_lowercase());
            if !letters || !begins || name.len() > LONGEST || name == "crucible" {
                return Some(Wrong::Name);
            }
            if taken.contains(name) {
                return Some(Wrong::Taken);
            }
        }
        let url = self.url.text.trim();
        if self.http && url.is_empty() {
            return Some(Wrong::NoAddress);
        }
        if self.http && !is_address(url) {
            return Some(Wrong::Address);
        }
        if !self.http && self.command.text.trim().is_empty() {
            return Some(Wrong::Command);
        }
        let mut seen = HashSet::new();
        for (at, row) in self.rows.iter().enumerate() {
            let name = row.name.text.trim();
            if name.is_empty() || name.contains(|it: char| it.is_whitespace() || it == '=' || it == ':') {
                return Some(Wrong::RowName(at));
            }
            // Nobody tells headers apart by how they are written.
            if !seen.insert(if self.http { name.to_lowercase() } else { name.to_owned() }) {
                return Some(Wrong::RowTwice(at));
            }
            if row.secret && !row.kept && row.value.text.is_empty() {
                return Some(Wrong::RowValue(at));
            }
        }
        if self.http && self.client.own {
            let client = self.client.said();
            let bad = |it: &str| !it.is_empty() && !is_address(it);
            return match () {
                () if client.id.is_empty() => Some(Wrong::Client),
                () if bad(&client.issuer) => Some(Wrong::Issuer),
                () if bad(&client.tokens) => Some(Wrong::Tokens),
                () => None,
            };
        }
        None
    }

    fn server(&self) -> McpSetup {
        let name = |row: &Row| row.name.text.trim().to_owned();
        let values = self.rows.iter().map(|it| (name(it), it.value.text.clone())).collect();
        let (env, headers) = if self.http { (Vec::new(), values) } else { (values, Vec::new()) };
        // A line cannot hold everything an argument can, so what was not touched stays as it was.
        let args = if self.args.text == self.old.args.join("\n") {
            self.old.args.clone()
        } else {
            self.args.text.lines().filter(|it| !it.trim().is_empty()).map(str::to_owned).collect()
        };
        McpSetup {
            name: self.name.text.trim().to_owned(),
            project: self.project,
            command: if self.http { String::new() } else { self.command.text.trim().to_owned() },
            args: if self.http { Vec::new() } else { args },
            env,
            url: self.http.then(|| self.url.text.trim().to_owned()),
            token: None,
            headers,
            secrets: self.rows.iter().filter(|it| it.secret).map(name).collect(),
            off: self.old.off,
            client: (self.http && self.client.own).then(|| self.client.said()),
        }
    }
}

/// How it is reached, in one line.
pub fn reached(server: &McpSetup) -> String {
    server.url.clone().unwrap_or_else(|| {
        let words = std::iter::once(&server.command).chain(&server.args);
        words.map(String::as_str).collect::<Vec<_>>().join(" ")
    })
}

/// A name every agent takes, close to the one it has.
fn plain(name: &str) -> String {
    let mut plain = String::new();
    for it in name.to_lowercase().chars() {
        let fits = it.is_ascii_lowercase() || it.is_ascii_digit() || it == '-' || it == '_';
        if fits {
            plain.push(it);
        } else if !plain.ends_with('-') {
            plain.push('-');
        }
    }
    let plain = plain.trim_start_matches(|it: char| !it.is_ascii_lowercase()).trim_end_matches('-');
    // All of it is ASCII here.
    let plain = &plain[..plain.len().min(LONGEST)];
    if plain.is_empty() { "server" } else { plain }.to_owned()
}

/// The same, and one that is still free.
fn suggested(name: &str, taken: &HashSet<&str>) -> String {
    let plain = plain(name);
    let free = |it: &str| !taken.contains(it) && it != "crucible";
    if free(&plain) {
        return plain;
    }
    let numbered = |at: usize| {
        let end = format!("-{at}");
        format!("{}{end}", &plain[..plain.len().min(LONGEST - end.len())])
    };
    (2..).map(numbered).find(|it| free(it)).unwrap_or(plain)
}

/// Whether what was found with an agent is set up in Crucible, maybe with a number behind its name.
pub fn is_set_up(found: &McpSetup, list: &[McpSetup]) -> bool {
    let plain = plain(&found.name);
    let named = |name: &str| {
        let rest = name.strip_prefix(&plain);
        rest.is_some_and(|it| {
            it.is_empty()
                || it
                    .strip_prefix('-')
                    .is_some_and(|it| !it.is_empty() && it.bytes().all(|it| it.is_ascii_digit()))
        })
    };
    let values = |it: &McpSetup| if it.url.is_some() { it.headers.clone() } else { it.env.clone() };
    let theirs = values(found);
    // A secret is typed anew, so nobody can say whether it is the same.
    let same = |own: &McpSetup| {
        let ours = values(own);
        let fits = |(name, value): &(String, String)| {
            ours.iter().any(|it| it.0 == *name && (found.secrets.contains(name) || it.1 == *value))
        };
        ours.len() == theirs.len() && theirs.iter().all(fits)
    };
    list.iter().filter(|it| it.project.is_none()).any(|own| {
        named(&own.name)
            && own.url.is_some() == found.url.is_some()
            && reached(own) == reached(found)
            && same(own)
    })
}

impl App {
    pub fn look_at_mcp(&self) {
        if let Some(link) = &self.link {
            link.mcp(Call::McpSetups);
        }
    }

    /// Reads what the agents have in their own settings once more.
    pub fn find_mcp(&mut self) {
        if let Some(link) = &self.link {
            link.mcp(Call::McpFound);
        }
    }

    pub fn mcp_known(&mut self, answer: Result<Vec<McpSetup>, Failure>) {
        match answer {
            Ok(list) => {
                let texts = self.texts(self.language.as_deref());
                let state = &mut self.set_up;
                let kept = state.form.take_if(|it| it.asking).map(|it| {
                    let edited = matches!(it.way, Way::Edit);
                    (if edited { texts.server_saved } else { texts.server_added }, it.server().name)
                });
                let gone = state.going.take().map(|it| (texts.server_removed, it));
                (state.list, state.failed) = (Some(list), None);
                for (said, name) in kept.into_iter().chain(gone) {
                    self.say_done(said, &name);
                }
                self.look_at_signs(false);
                self.look_at_troubles();
                self.sign_in_wanted();
            }
            Err(failure) => {
                let state = &mut self.set_up;
                state.going = None;
                match state.form.as_mut().filter(|it| it.asking) {
                    Some(form) => (form.asking, form.failed) = (false, Some(failure)),
                    None => state.failed = Some(failure),
                }
                self.look_at_mcp();
            }
        }
    }

    /// The names that are there already where the new one is for.
    fn mcp_names(&self, project: Option<ProjectId>) -> HashSet<&str> {
        let list = self.set_up.list.iter().flatten();
        list.filter(|it| it.project == project).map(|it| it.name.as_str()).collect()
    }

    pub fn mcp_wrong(&self) -> Option<Wrong> {
        let form = self.set_up.form.as_ref().filter(|it| it.tried)?;
        form.wrong(&self.mcp_names(form.project))
    }

    pub fn add_mcp(&mut self) {
        self.set_up.form = Some(Form::of(Way::New, self.scope(), McpSetup::default()));
    }

    pub fn edit_mcp(&mut self, which: &Which) {
        let found = self.set_up.list.iter().flatten().find(|it| it.name == which.0 && it.project == which.1);
        if let Some(server) = found.cloned() {
            self.set_up.form = Some(Form::of(Way::Edit, which.1, server));
        }
    }

    pub fn import_mcp(&mut self, found: &McpFound) {
        let name = suggested(&found.setup.name, &self.mcp_names(self.scope()));
        let server = McpSetup { name, ..found.setup.clone() };
        self.set_up.form = Some(Form::of(Way::Import(found.dropped.clone()), self.scope(), server));
    }

    pub fn mcp_field(&mut self, of: fn(&mut Form) -> &mut TextEdit) -> &mut TextEdit {
        of(self.set_up.form.get_or_insert_default())
    }

    /// The name or the value of a variable or header.
    pub fn mcp_row(&mut self, at: usize, value: bool) -> &mut TextEdit {
        let form = self.set_up.form.get_or_insert_default();
        if form.rows.len() <= at {
            form.rows.resize_with(at + 1, Row::default);
        }
        let row = &mut form.rows[at];
        if value { &mut row.value } else { &mut row.name }
    }

    /// Sets it up as the dialog says, unless something is wrong there.
    pub fn keep_mcp(&mut self) {
        let project = self.set_up.form.as_ref().and_then(|it| it.project);
        let wrong = self.set_up.form.as_ref().is_some_and(|it| it.wrong(&self.mcp_names(project)).is_some());
        let linked = self.link.is_some();
        let Some(form) = self.set_up.form.as_mut().filter(|it| !it.asking) else { return };
        (form.tried, form.failed) = (true, None);
        if wrong {
            return;
        }
        form.asking = linked;
        let new = !matches!(form.way, Way::Edit);
        let server = form.server();
        self.set_up.signs.next = (new && server.url.is_some()).then(|| (server.name.clone(), server.project));
        if !linked {
            self.set_up.form = None;
        }
        self.put_mcp(server);
    }

    /// Shown at once.
    fn put_mcp(&mut self, server: McpSetup) {
        if let Some(list) = &mut self.set_up.list {
            let mut told = server.clone();
            let secret = |it: &&mut (String, String)| server.secrets.contains(&it.0);
            told.env.iter_mut().chain(&mut told.headers).filter(secret).for_each(|it| it.1.clear());
            if let Some(client) = &mut told.client {
                client.kept |= !client.secret.is_empty();
                client.secret.clear();
            }
            match list.iter_mut().find(|it| it.name == server.name && it.project == server.project) {
                Some(known) => *known = told,
                None => list.push(told),
            }
        }
        if let Some(link) = &self.link {
            link.mcp(Call::SetUpMcp { server });
        }
    }

    pub fn switch_mcp(&mut self, which: &Which) {
        let found = self.set_up.list.iter().flatten().find(|it| it.name == which.0 && it.project == which.1);
        if let Some(server) = found.cloned() {
            self.put_mcp(McpSetup { off: !server.off, ..server });
        }
    }

    pub fn remove_mcp(&mut self) {
        let Some((name, project)) = self.set_up.removing.take() else { return };
        if let Some(list) = &mut self.set_up.list {
            list.retain(|it| !(it.name == name && it.project == project));
        }
        if let Some(link) = &self.link {
            self.set_up.going = Some(name.clone());
            link.mcp(Call::RemoveMcp { name, project });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn docs() -> McpSetup {
        McpSetup {
            name: "docs".into(),
            command: "npx".into(),
            args: vec!["-y".into(), "a b".into(), String::new()],
            env: vec![("KEY".into(), String::new()), ("HOST".into(), "${HOST}".into())],
            secrets: vec!["KEY".into()],
            ..McpSetup::default()
        }
    }

    #[test]
    fn what_was_not_touched_stays_as_it_was() {
        let mut form = Form::of(Way::Edit, None, docs());
        assert_eq!(form.server(), docs());
        assert_eq!(form.wrong(&HashSet::from(["docs"])), None, "its own name is not taken");
        form.args = TextEdit::new("-y\n\ndocs-mcp");
        assert_eq!(form.server().args, ["-y", "docs-mcp"]);
        // Taken over from an agent, its secret has to be typed.
        let form = Form::of(Way::Import(Vec::new()), None, docs());
        assert_eq!(form.wrong(&HashSet::new()), Some(Wrong::RowValue(0)));
    }

    #[test]
    fn what_no_agent_could_use_is_said() {
        let with = |name: &str, url: &str| {
            let server = McpSetup { name: name.into(), url: Some(url.into()), ..McpSetup::default() };
            Form::of(Way::New, None, server)
        };
        let none = HashSet::new();
        assert_eq!(with("My docs", "https://a.example").wrong(&none), Some(Wrong::Name));
        assert_eq!(with("crucible", "https://a.example").wrong(&none), Some(Wrong::Name));
        assert_eq!(with("docs", "https://a.example").wrong(&HashSet::from(["docs"])), Some(Wrong::Taken));
        assert_eq!(with("docs", " ").wrong(&none), Some(Wrong::NoAddress));
        assert_eq!(with("docs", "ftp://a.example").wrong(&none), Some(Wrong::Address));
        assert_eq!(with("docs", "https://").wrong(&none), Some(Wrong::Address));
        let mut form = with("docs", "https://a.example/mcp");
        assert_eq!(form.wrong(&none), None);
        let row = |name: &str| Row { name: TextEdit::new(name), value: TextEdit::new("v"), ..Row::default() };
        form.rows = vec![row("X-Team"), row("x-team")];
        assert_eq!(form.wrong(&none), Some(Wrong::RowTwice(1)));
        form.rows = vec![row("X Team")];
        assert_eq!(form.wrong(&none), Some(Wrong::RowName(0)));
        assert_eq!(Form::default().wrong(&none), Some(Wrong::Name));
    }

    #[test]
    fn a_server_of_an_agent_is_known_again() {
        assert_eq!(plain("My Docs (new)"), "my-docs-new");
        assert_eq!(plain("42"), "server");
        assert_eq!(suggested("Docs", &HashSet::from(["docs", "docs-2"])), "docs-3");
        let own = |name: &str| McpSetup { name: name.into(), ..docs() };
        assert!(is_set_up(&docs(), &[own("docs-2")]));
        assert!(!is_set_up(&docs(), &[own("docs-old")]));
        let other = McpSetup { command: "bunx".into(), ..docs() };
        assert!(!is_set_up(&docs(), &[other]));
    }
}
