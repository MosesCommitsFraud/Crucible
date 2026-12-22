//! MCP servers set up in Crucible: for all projects or one, and given to every agent with its session. The
//! agents' own settings stay as they are.

use crucible_kit::{Look, button, icon_button};
use crucible_proto::{Call, Failure, McpSetup, ProjectId};
use crucible_theme::{font, icons};
use rune::{El, TextEdit, Tx, row, text};
use rune_kit::{SegmentedControl, TextInput};

use crate::app::App;
use crate::settings::{group, line};

#[derive(Default)]
pub struct Mcp {
    /// What is set up, once the daemon said it.
    pub list: Option<Vec<McpSetup>>,
    pub name: TextEdit,
    /// A program with its arguments, or an address over HTTP.
    pub command: TextEdit,
    /// Variables for the program, as `NAME=value` apart by spaces.
    pub env: TextEdit,
    /// What a server over HTTP gets to know who asks.
    pub token: TextEdit,
    /// Whether the new one is for the project in front only.
    pub here: bool,
    pub failed: Option<Failure>,
}

impl App {
    pub fn look_at_mcp(&self) {
        if let Some(link) = &self.link {
            link.mcp(Call::McpSetups);
        }
    }

    /// Sets up the server as the fields say. Shown at once.
    pub fn set_up_mcp(&mut self) {
        let Some(server) = typed(&self.set_up, self.set_up.here.then(|| self.project()).flatten()) else {
            return;
        };
        if let Some(list) = &mut self.set_up.list {
            list.retain(|it| !(it.name == server.name && it.project == server.project));
            list.push(server.clone());
        }
        self.set_up.name = TextEdit::default();
        self.set_up.command = TextEdit::default();
        self.set_up.env = TextEdit::default();
        self.set_up.token = TextEdit::default();
        self.set_up.failed = None;
        if let Some(link) = &self.link {
            link.mcp(Call::SetUpMcp { server });
        }
    }

    fn remove_mcp(&mut self, name: &str, project: Option<ProjectId>) {
        if let Some(list) = &mut self.set_up.list {
            list.retain(|it| !(it.name == name && it.project == project));
        }
        if let Some(link) = &self.link {
            link.mcp(Call::RemoveMcp { name: name.to_owned(), project });
        }
    }
}

/// The server the fields describe, if they describe one.
fn typed(mcp: &Mcp, project: Option<ProjectId>) -> Option<McpSetup> {
    let name = mcp.name.text.trim().to_owned();
    let said = mcp.command.text.trim();
    if name.is_empty() || said.is_empty() {
        return None;
    }
    let env = mcp.env.text.split_whitespace().filter_map(|it| it.split_once('='));
    let env = env.map(|(name, value)| (name.to_owned(), value.to_owned())).collect();
    if over_http(said) {
        let token = Some(mcp.token.text.trim()).filter(|it| !it.is_empty()).map(str::to_owned);
        return Some(McpSetup {
            name,
            project,
            url: Some(said.to_owned()),
            env,
            token,
            ..McpSetup::default()
        });
    }
    let mut words = words(said).into_iter();
    let command = words.next()?;
    Some(McpSetup { name, project, command, args: words.collect(), env, ..McpSetup::default() })
}

fn over_http(said: &str) -> bool {
    said.starts_with("http://") || said.starts_with("https://")
}

/// Apart by spaces, but for what stands in quotes.
fn words(said: &str) -> Vec<String> {
    let (mut all, mut word, mut quoted, mut any) = (Vec::new(), String::new(), false, false);
    for it in said.chars() {
        match it {
            '"' => (quoted, any) = (!quoted, true),
            it if it.is_whitespace() && !quoted => {
                if any {
                    all.push(std::mem::take(&mut word));
                }
                any = false;
            }
            it => (_, any) = (word.push(it), true),
        }
    }
    if any {
        all.push(word);
    }
    all
}

pub fn page(app: &App, look: &Look) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let head = text(texts.mcp_set_detail).key("head").font(font::UI).color(theme.muted).wrap().pb(12.0);
    let place = |project: Option<ProjectId>| match project {
        None => texts.mcp_set_everywhere.to_owned(),
        Some(id) => app.state.projects.get(&id).map_or_else(|| id.to_string(), |it| it.name.clone()),
    };
    let rows: Vec<El> = match &app.set_up.list {
        None => Vec::new(),
        Some(list) if list.is_empty() => vec![line(look, texts.mcp_set_none, None).key("none")],
        Some(list) => list
            .iter()
            .map(|server| {
                let what = match &server.url {
                    Some(url) => url.clone(),
                    None => std::iter::once(&server.command)
                        .chain(&server.args)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" "),
                };
                let signed =
                    server.token.as_ref().map_or(String::new(), |_| format!(" · {}", texts.mcp_set_signed));
                let detail = format!("{what}{signed} · {}", place(server.project));
                let (name, project) = (server.name.clone(), server.project);
                let remove = icon_button(look, &icons::TRASH, texts.remove)
                    .key("remove")
                    .on_press(move |app: &mut App, _: &mut Tx| app.remove_mcp(&name, project));
                let key = format!(
                    "{}-{}",
                    server.name,
                    server.project.map_or_else(String::new, |it| it.to_string())
                );
                line(look, &server.name, Some(&detail)).key(key).child(remove)
            })
            .collect(),
    };
    let field = |edit: &TextEdit, label: &str, hint: &str, of: fn(&mut App) -> &mut TextEdit| {
        TextInput::new(edit)
            .label(label)
            .placeholder(hint)
            .width(Some(320.0))
            .on_edit(of)
            .on_submit(|app: &mut App, _| app.set_up_mcp())
            .build(&theme.kit)
    };
    let mut add = vec![
        line(look, texts.mcp_set_name, None).key("name").child(
            field(&app.set_up.name, texts.mcp_set_name, "docs", |app| &mut app.set_up.name).key("field"),
        ),
        line(look, texts.mcp_set_command, Some(texts.mcp_set_command_detail)).key("command").child(
            field(&app.set_up.command, texts.mcp_set_command, "npx -y docs-mcp", |app| {
                &mut app.set_up.command
            })
            .key("field"),
        ),
        line(look, texts.mcp_set_env, Some(texts.mcp_set_env_detail)).key("env").child(
            field(&app.set_up.env, texts.mcp_set_env, "API_KEY=…", |app| &mut app.set_up.env).key("field"),
        ),
    ];
    // A program gets what it needs in its variables, a server over HTTP a token.
    if over_http(app.set_up.command.text.trim()) {
        let token = TextInput::new(&app.set_up.token)
            .label(texts.mcp_set_token)
            .placeholder("…")
            .secure()
            .width(Some(320.0))
            .on_edit(|app: &mut App| &mut app.set_up.token)
            .on_submit(|app: &mut App, _| app.set_up_mcp())
            .build(&theme.kit);
        add.push(line(look, texts.mcp_set_token, Some(texts.mcp_set_token_detail)).key("token").child(token));
    }
    if let Some(project) = app.project() {
        let names = [texts.mcp_set_everywhere.to_owned(), place(Some(project))];
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let control = SegmentedControl::new(&names, Some(usize::from(app.set_up.here)))
            .key("choice")
            .label(texts.mcp_set_where)
            .fit()
            .look(theme.segmented())
            .on_pick(|app: &mut App, at, _| app.set_up.here = at == 1)
            .build(&theme.kit);
        add.push(line(look, texts.mcp_set_where, None).key("where").child(control));
    }
    let ready = typed(&app.set_up, None).is_some();
    let go = button(look, texts.mcp_set_add, false, ready, App::set_up_mcp).key("add");
    add.push(row().key("go").w_full().px(14.0).py(10.0).child(rune::spacer()).child(go));
    if let Some(failure) = &app.set_up.failed {
        let said = crate::reason::said(failure, texts);
        add.push(text(said).key("failed").font(font::SMALL).color(theme.attention).wrap().px(14.0).py(10.0));
    }
    let mut all = vec![
        head,
        group(look, "servers", Some(texts.mcp_set_servers), rows),
        group(look, "add", Some(texts.mcp_set_new), add),
    ];
    all.extend(crate::own_tools::switches(app, look));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_line_and_its_variables_are_read() {
        assert_eq!(
            words(r#"npx -y "my server" --dir "C:/a b""#),
            ["npx", "-y", "my server", "--dir", "C:/a b"]
        );
        assert_eq!(words(r#"run """#), ["run", ""]);
        let mcp = Mcp {
            name: TextEdit::new("docs"),
            command: TextEdit::new("docs-mcp --fast"),
            env: TextEdit::new("KEY=v OTHER=a=b"),
            ..Mcp::default()
        };
        let server = typed(&mcp, None).unwrap();
        assert_eq!(
            (server.command.as_str(), server.args.as_slice()),
            ("docs-mcp", ["--fast".to_owned()].as_slice())
        );
        assert_eq!(server.env, [("KEY".into(), "v".into()), ("OTHER".into(), "a=b".into())]);
        let web = Mcp { command: TextEdit::new("https://example.com/mcp"), ..mcp };
        let server = typed(&web, None).unwrap();
        assert_eq!((server.url.as_deref(), server.token), (Some("https://example.com/mcp"), None));
        let signed = Mcp { token: TextEdit::new(" t0 "), ..web };
        assert_eq!(typed(&signed, None).unwrap().token.as_deref(), Some("t0"));
        assert!(typed(&Mcp::default(), None).is_none());
    }
}
