//! The tools of Crucible that agents get, in groups that can be switched off.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::ToolLeave;
use crucible_theme::size;
use rune::{El, row};
use rune_kit::{ControlSize, Switch};

use super::super::line;
use super::super::lines::{card, headed, held};
use super::super::looks::fold::folded;
use super::head;
use crate::app::App;

/// A switch for each group of Crucible's own tools.
pub fn switches(app: &App, look: &Look) -> Option<El> {
    let texts = look.texts;
    let off = app.machine.groups_off.as_ref()?;
    let groups = [
        ("threads", texts.tools_threads, texts.tools_threads_detail),
        ("thread-control", texts.tools_thread_control, texts.tools_thread_control_detail),
        ("projects", texts.tools_projects, texts.tools_projects_detail),
        ("mcp-control", texts.tools_mcp_control, texts.tools_mcp_control_detail),
        ("agents", texts.tools_agents, texts.tools_agents_detail),
        ("machine", texts.tools_machine, texts.tools_machine_detail),
        ("machines", texts.machines, texts.tools_machines_detail),
        ("storage", texts.storage, texts.tools_storage_detail),
        ("models", texts.local_models, texts.tools_models_detail),
        ("model-control", texts.tools_model_control, texts.tools_model_control_detail),
        ("vms", texts.vms, texts.tools_vms_detail),
        ("vm-control", texts.tools_vm_control, texts.tools_vm_control_detail),
        ("forge", texts.tools_forge, texts.tools_forge_detail),
        ("forge-write", texts.tools_forge_write, texts.tools_forge_write_detail),
    ];
    let rows = groups.into_iter().map(|(id, name, detail)| {
        let on = !off.iter().any(|it| it == id);
        let switch = Switch::new(on)
            .key("switch")
            .label(name)
            .hide_label()
            .control_size(ControlSize::Regular)
            .on_toggle(move |app: &mut App| app.switch_tool_group(id, !on))
            .build(&look.theme.kit)
            .min_h(size::TARGET)
            .center_y();
        line(look, name, Some(detail)).key(id).child(held(look, switch))
    });
    let head = head(look, texts.own_tools, texts.own_tools_detail, None);
    Some(headed("own-tools", head, card(look, rows.collect())))
}

/// The tools that may be used without asking, until that is taken back.
pub fn allowed(app: &App, look: &Look) -> Option<El> {
    let texts = look.texts;
    let scope = app.scope();
    let shown = app.machine.leaves.iter().filter(|it| scope.is_none_or(|scope| it.project == scope));
    let shown: Vec<&ToolLeave> = shown.collect();
    if shown.is_empty() {
        return None;
    }
    let one = |(at, it): (usize, &&ToolLeave)| {
        let project = app.state.projects.get(&it.project).map(|it| it.name.clone()).unwrap_or_default();
        let account = app.accounts.iter().find(|known| known.id == it.account);
        let account = account.map_or(&it.account, |it| &it.name);
        let detail = format!("{project} · {account}");
        let said = format!("{} · {detail}", texts.revoke_tool.replacen("{}", &it.tool, 1));
        let button = Button::new(texts.revoke).said(&said).kind(Kind::Outline).size(Size::Sm);
        let one = vec![(*it).clone()];
        let button = button.build(look, move |app: &mut App| app.revoke_tools(one.clone())).key("revoke");
        line(look, &it.tool, Some(&detail)).key(format!("leave-{at}")).child(button)
    };
    let mut rows: Vec<El> = shown.iter().enumerate().map(one).collect();
    let all: Vec<ToolLeave> = shown.iter().map(|it| (*it).clone()).collect();
    let summary = (texts.tools_allowed)(all.len());
    let reset = Button::new(texts.reset_all).kind(Kind::Ghost).size(Size::Sm);
    let reset = reset.build(look, move |app: &mut App| app.revoke_tools(all.clone())).key("reset");
    rows.push(row().key("all").w_full().px(16.0).py(8.0).justify_end().child(reset));
    Some(folded(app, look, ("tools-allowed", texts.own_tools, &summary), rows, |it| &mut it.leaves))
}
