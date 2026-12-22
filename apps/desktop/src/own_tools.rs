//! The tools of Crucible that agents get, in groups that can be switched off.

use crucible_kit::Look;
use crucible_theme::{font, size};
use rune::{El, text};
use rune_kit::Switch;

use crate::app::App;
use crate::settings::{group, line};

/// A switch for each group of Crucible's own tools.
pub fn switches(app: &App, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let off = app.machine.groups_off.as_ref()?;
    let groups = [
        ("threads", texts.tools_threads, texts.tools_threads_detail),
        ("agents", texts.tools_agents, texts.tools_agents_detail),
        ("machine", texts.tools_machine, texts.tools_machine_detail),
        ("storage", texts.storage, texts.tools_storage_detail),
        ("models", texts.local_models, texts.tools_models_detail),
        ("model-control", texts.tools_model_control, texts.tools_model_control_detail),
        ("vms", texts.vms, texts.tools_vms_detail),
        ("vm-control", texts.tools_vm_control, texts.tools_vm_control_detail),
        ("forge", texts.tools_forge, texts.tools_forge_detail),
        ("forge-write", texts.tools_forge_write, texts.tools_forge_write_detail),
        ("browser", texts.browser, texts.tools_browser_detail),
        ("browser-logins", texts.tools_browser_logins, texts.tools_browser_logins_detail),
    ];
    let about = text(texts.own_tools_detail)
        .key("about")
        .font(font::SMALL)
        .color(theme.muted)
        .wrap()
        .px(14.0)
        .py(10.0);
    let rows = groups.into_iter().map(|(id, name, detail)| {
        let on = !off.iter().any(|it| it == id);
        let switch = Switch::new(on)
            .key("switch")
            .label(name)
            .hide_label()
            .on_toggle(move |app: &mut App| app.switch_tool_group(id, !on))
            .build(&theme.kit)
            .min_h(size::TARGET)
            .center_y();
        line(look, name, Some(detail)).child(switch).key(id)
    });
    Some(group(look, "own-tools", Some(texts.own_tools), std::iter::once(about).chain(rows).collect()))
}
