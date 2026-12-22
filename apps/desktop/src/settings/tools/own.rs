//! The tools of Crucible that agents get, in groups that can be switched off.

use crucible_kit::Look;
use crucible_theme::size;
use rune::El;
use rune_kit::{ControlSize, Switch};

use super::super::line;
use super::super::lines::{card, headed, held};
use super::head;
use crate::app::App;

/// A switch for each group of Crucible's own tools.
pub fn switches(app: &App, look: &Look) -> Option<El> {
    let texts = look.texts;
    let off = app.machine.groups_off.as_ref()?;
    let groups = [
        ("threads", texts.tools_threads, texts.tools_threads_detail),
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
