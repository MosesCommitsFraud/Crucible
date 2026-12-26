//! The dialog that adds a computer: its address, and then whatever has to be settled before it is connected.

use crucible_client::ssh::{Trouble, program_for};
use crucible_kit::{Button, Kind, Look, Size, Sunk, Texts, working};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, LiveRegion, TextEdit, col, row, spacer, text};
use rune_kit::{Dialog, TextInput};

use crate::app::App;
use crate::others::{Joining, Step};
use crate::storage::bytes;

/// The fields for the name of the computer and for that of the user there.
pub const NAME: &str = "join-name";
pub const USER: &str = "join-user";

const WIDTH: f32 = 768.0;
/// So many names are offered at most.
const OFFERED: usize = 5;

/// What a button says and does.
type Act = (&'static str, fn(&mut App));

fn quiet(key: &str, said: &str, look: &Look) -> El {
    text(said.to_owned()).key(key).font(font::SMALL).color(look.theme.t.muted_foreground).wrap()
}

fn busy(said: &str, look: &Look) -> El {
    row()
        .key("busy")
        .gap(8.0)
        .center_y()
        .child(working(look, look.theme.t.muted_foreground))
        .child(quiet("said", said, look))
        .live_region(LiveRegion::Polite)
}

pub fn said_trouble<'a>(trouble: &'a Trouble, texts: &Texts) -> &'a str {
    match trouble {
        Trouble::NoSsh => texts.machine_no_ssh,
        Trouble::Unknown => texts.machine_key_far,
        Trouble::Changed => texts.machine_key_changed,
        Trouble::Denied => texts.machine_denied,
        Trouble::Other(said) => said,
    }
}

/// What is said about the step, and what can be done now.
fn step(step: &Step, look: &Look) -> (Vec<El>, Option<Act>) {
    let (t, texts) = (&look.theme.t, look.texts);
    let said = |key: &str, it: &str| quiet(key, it, look);
    let connect: Option<Act> = Some((texts.add_environment, App::look_at_machine));
    let again: Option<Act> = Some((texts.check_again, App::look_at_machine));
    match step {
        Step::Asking => (Vec::new(), connect),
        Step::Wrong => {
            let wrong = said("wrong", texts.machine_address_wrong).color(t.destructive_foreground);
            (vec![wrong.role("alert")], connect)
        }
        Step::Looking => (vec![busy(texts.machine_looking, look)], None),
        Step::Installing => (vec![busy(texts.machine_installing, look)], None),
        Step::Unknown(keys) => {
            let prints = keys.prints.iter().enumerate().map(|(at, it)| {
                let print = text(it.clone()).key(format!("print-{at}")).font(font::CODE).color(t.foreground);
                print.wrap().wrap_anywhere().selectable(true)
            });
            let why = said("why", texts.machine_key_why);
            (std::iter::once(why).chain(prints).collect(), Some((texts.machine_trust, App::trust_machine)))
        }
        Step::Found(found) => {
            let free = found.free.map(|it| texts.machine_free.replacen("{}", &bytes(it, texts), 1));
            let about = format!("{} {}", found.system, found.machine);
            let about = std::iter::once(about).chain(free).collect::<Vec<_>>().join(" · ");
            let mut all = vec![said("about", &about).color(t.foreground)];
            all.extend(found.root.then(|| said("root", texts.machine_root).color(t.warning_foreground)));
            all.extend(found.ends.then(|| said("ends", texts.machine_ends).color(t.warning_foreground)));
            if found.daemon.is_some() {
                return (all, Some((texts.add_environment, App::join_now)));
            }
            if program_for(found).is_some() {
                all.push(said("install", texts.machine_install_why));
                return (all, Some((texts.machine_install, App::install_there)));
            }
            all.push(said("by-hand", texts.machine_by_hand));
            (all, again)
        }
        Step::Failed(trouble) => {
            let why = said("trouble", said_trouble(trouble, texts))
                .color(t.destructive_foreground)
                .wrap_anywhere()
                .role("alert");
            (vec![why], again)
        }
    }
}

/// A field below its name.
fn field(
    look: &Look,
    key: &'static str,
    (name, hint): (&str, &str),
    edit: &TextEdit,
    of: fn(&mut Joining) -> &mut TextEdit,
) -> El {
    let input = TextInput::new(edit)
        .label(name)
        .placeholder(hint)
        .width(None)
        .on_edit(move |app: &mut App| match &mut app.others.joining {
            Some(joining) => {
                // What was found out is about another address.
                joining.step = Step::Asking;
                of(joining)
            }
            None => &mut app.list.search,
        })
        .on_submit(|app: &mut App, _| app.look_at_machine())
        .build(&look.theme.kit)
        .sunk_line(look)
        .key(key);
    let name = text(name.to_owned()).key("name").font(font::SMALL_MEDIUM).color(look.theme.t.foreground);
    col().key(format!("{key}-field")).w_full().gap(6.0).child(name).child(input)
}

/// The names the user's own SSH knows, while something else is written.
fn offered(joining: &Joining, look: &Look) -> Option<El> {
    let t = &look.theme.t;
    let said = joining.said.text.trim().to_lowercase();
    if !matches!(joining.step, Step::Asking | Step::Wrong)
        || joining.names.iter().any(|it| it.to_lowercase() == said)
    {
        return None;
    }
    let fit: Vec<_> =
        joining.names.iter().filter(|it| it.to_lowercase().contains(&said)).take(OFFERED).collect();
    let lines = fit.into_iter().enumerate().map(|(at, name)| {
        let of = name.clone();
        row()
            .key(format!("name-{at}"))
            .h(24.0)
            .px(8.0)
            .center_y()
            .radius(size::SMALL_ROW_RADIUS)
            .border(1.0, t.border)
            .hover_fill(look.theme.calm.rest)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(name.clone())
            .focusable(true)
            .focus_ring(2.0, 0.0, look.focus)
            .child(text(name.clone()).font(font::SMALL_MEDIUM).color(t.muted_foreground))
            .on_press(move |app: &mut App| {
                if let Some(joining) = &mut app.others.joining {
                    joining.said = TextEdit::new(of.clone());
                }
            })
    });
    let lines: Vec<_> = lines.collect();
    (!lines.is_empty()).then(|| row().key("names").w_full().gap(6.0).flex_wrap().children(lines))
}

pub fn join(joining: &Joining, look: &Look, layer: &mut Vec<El>) {
    let (t, texts) = (&look.theme.t, look.texts);
    let leave = |app: &mut App| app.others.joining = None;
    let name = field(look, NAME, (texts.ssh_host, texts.ssh_host_hint), &joining.said, |it| &mut it.said);
    let user = field(look, USER, (texts.ssh_user, "root"), &joining.user, |it| &mut it.user);
    let port = field(look, "join-port", (texts.ssh_port, "22"), &joining.port, |it| &mut it.port);
    let second = row().key("second").w_full().gap(12.0).child(user.w(0.0).grow(1.0)).child(port.w(112.0));
    let (said, act) = step(&joining.step, look);
    let ready = !joining.said.text.trim().is_empty();
    let act = act.map(|(name, act)| {
        let button = Button::new(name).kind(Kind::Outline).size(Size::Sm);
        let button = if name == texts.add_environment { button.glyph(&icons::PLUS) } else { button };
        button.enabled(ready).build(look, act).key("act").w_full().justify_center()
    });
    let said = (!said.is_empty()).then(|| col().key("step").w_full().gap(8.0).children(said));
    let title = text(texts.add_environment).key("title").font(font::DIALOG).color(t.foreground);
    let why = text(texts.machine_how).key("why").font(font::UI).color(t.muted_foreground).wrap();
    let close = Button::sign(&icons::X, texts.close).kind(Kind::GhostMuted).build(look, leave).key("close");
    let head = col()
        .key("head")
        .w_full()
        .gap(8.0)
        .child(row().w_full().child(title.role("heading")).child(spacer()).child(close.mt(-8.0).mr(-8.0)))
        .child(why);
    let fields =
        col().key("fields").w_full().gap(12.0).child(name).children(offered(joining, look)).child(second);
    let dialog = Dialog::new("join", texts.add_environment)
        .header(false)
        .layer_margin(size::DIALOG_MARGIN)
        .open(true)
        .width(WIDTH)
        .fit()
        .body_padded(true)
        .on_close(leave)
        .child(col().w_full().gap(16.0).child(head).child(fields).children(said).children(act));
    crate::sheet::over(dialog, look, layer);
}
