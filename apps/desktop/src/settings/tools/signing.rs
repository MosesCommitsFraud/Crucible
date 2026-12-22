//! The buttons and the dialog to sign in to an MCP server.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{McpSetup, McpSign};
use crucible_theme::{font, icons};
use rune::{El, LiveRegion, Tx, col, row, text};
use rune_kit::TextInput;

use super::dialog::{drawn, label};
use crate::app::App;
use crate::mcp::Which;
use crate::mcp::signing::Step;
use crate::reason;
use crate::sheet::Sheet;

const ADDRESS: &str = "mcp-address";

pub fn sign_of(app: &App, server: &McpSetup) -> Option<McpSign> {
    let known = app.set_up.signs.known.get(&(server.name.clone(), server.project)).copied();
    known.filter(|_| server.url.is_some() && !server.off)
}

/// What can be done about the sign-in to a server.
pub fn act(app: &App, server: &McpSetup, look: &Look) -> Option<El> {
    let texts = look.texts;
    let which: Which = (server.name.clone(), server.project);
    let signs = &app.set_up.signs;
    let linked = app.link.is_some();
    let sign = sign_of(app, server)?;
    let leaves = signs.leaving.contains(&which);
    let (key, name, said, kind, free) = match sign {
        McpSign::In if leaves => ("sign-out", texts.signing_out, texts.mcp_sign_out_of, Kind::Outline, false),
        McpSign::In => ("sign-out", texts.sign_out, texts.mcp_sign_out_of, Kind::Outline, true),
        McpSign::Out => ("sign-in", texts.sign_in, texts.mcp_sign_in_to, Kind::Main, true),
        McpSign::Unreachable if signs.checking => {
            ("check", texts.mcp_checking, texts.mcp_check_one, Kind::Outline, false)
        }
        McpSign::Unreachable => ("check", texts.mcp_check_again, texts.mcp_check_one, Kind::Outline, true),
        McpSign::Fine => return None,
    };
    let said = said.replacen("{}", &server.name, 1);
    let button = Button::new(name).said(&said).kind(kind).size(Size::Sm).enabled(linked && free);
    let act = button.build(look, move |app: &mut App| match sign {
        McpSign::In => app.sign_out_of_mcp(&which),
        McpSign::Out => app.sign_in_mcp(&which),
        _ => app.look_at_signs(true),
    });
    Some(act.key(key))
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(open) = &app.set_up.signs.open else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    let back = |app: &mut App| app.set_up.signs.open = None;
    let starting = (open.step == Step::Starting).then(|| {
        let said = text(texts.mcp_signing_in).key("starting").font(font::UI).color(t.muted_foreground);
        said.live_region(LiveRegion::Polite)
    });
    let page = open.page.as_ref().map(|page| {
        let (visited, copied) = (page.clone(), page.clone());
        let visit = Button::new(texts.mcp_open_page)
            .kind(Kind::Outline)
            .size(Size::Sm)
            .glyph(&icons::EXTERNAL_LINK)
            .build(look, move |_: &mut App, tx: &mut Tx| {
                let _ = tx.open_url(&visited);
                tx.focus_when_shown(ADDRESS, false);
            })
            .key("visit");
        let copy = Button::new(texts.copy_link)
            .kind(Kind::Ghost)
            .size(Size::Sm)
            .glyph(if open.copied { &icons::CHECK } else { &icons::COPY })
            .build(look, move |app: &mut App, tx: &mut Tx| {
                tx.copy(copied.clone());
                if let Some(open) = &mut app.set_up.signs.open {
                    open.copied = true;
                }
            })
            .key("copy");
        let waits = open.step == Step::Finishing;
        let input = TextInput::new(&app.set_up.signs.address)
            .label(texts.mcp_address)
            .width(None)
            .on_edit(|app: &mut App| &mut app.set_up.signs.address)
            .on_submit(|app: &mut App, _| app.finish_mcp_sign_in());
        let input = drawn(input, ADDRESS, false, look).h(32.0);
        let input = if waits { input.opacity(0.6).inert() } else { input };
        let field = col().key("address").w_full().gap(6.0).child(label(texts.mcp_address, look)).child(input);
        col()
            .key("page")
            .w_full()
            .gap(16.0)
            .child(row().key("ways").flex_wrap().gap(8.0).child(visit).child(copy))
            .child(field)
    });
    let failed = match &open.step {
        Step::Failed(failure) => {
            let said = text(reason::said(failure, texts)).key("failed").font(font::UI);
            Some(said.color(t.destructive_foreground).wrap().role("alert"))
        }
        _ => None,
    };
    let cancel = Button::new(texts.cancel).kind(Kind::Outline).build(look, back).key("cancel");
    let act = if open.page.is_none() && matches!(open.step, Step::Failed(_)) {
        Button::new(texts.try_again).kind(Kind::Main).build(look, App::sign_in_mcp_again)
    } else {
        let finish = Button::new(texts.mcp_finish).kind(Kind::Main).enabled(app.set_up.signs.can_finish());
        finish.build(look, App::finish_mcp_sign_in)
    };
    Sheet {
        key: "mcp-sign-in",
        title: &texts.mcp_sign_in_to.replacen("{}", &open.which.0, 1),
        why: texts.mcp_sign_in_why,
        width: 512.0,
        body: Some(col().w_full().gap(12.0).children(starting).children(page).children(failed)),
        buttons: vec![cancel, act.key("act")],
        back,
    }
    .bare(look, layer);
}
