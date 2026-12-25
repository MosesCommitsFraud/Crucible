//! Virtual machines made from a template: the dialog that asks for a name and a size, and what is said once one stays
//! because there is work in it.

use crucible_kit::{Button, Kind, Look, Sunk};
use crucible_proto::machine::{CPUS, CopyOf, MEMORY, Machine, MachineAct, copy_name};
use crucible_proto::{Failure, Reason};
use crucible_theme::font;
use rune::{El, TextEdit, col, row, text};
use rune_kit::TextInput;

use crate::app::App;
use crate::handing::Home;
use crate::sheet::Sheet;

const WIDTH: f32 = 440.0;

/// A copy as it is typed into its dialog: a new one of a template, or one that gets another size.
pub struct Making {
    pub home: Home,
    pub machine: String,
    /// The id of the template, or of the virtual machine if there is one already.
    pub of: Of,
    pub name: TextEdit,
    pub memory: TextEdit,
    pub cpus: TextEdit,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Of {
    Template(String),
    Vm(String),
}

/// Memory in GB, as it is typed.
pub fn gigabytes(megabytes: u32) -> String {
    let all = format!("{:.2}", f64::from(megabytes) / 1024.0);
    all.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The same in MB.
pub fn megabytes(said: &str) -> Option<u32> {
    let all: f64 = said.trim().replace(',', ".").parse().ok()?;
    (0.0..=2_000_000.0).contains(&all).then_some((all * 1024.0).round() as u32)
}

impl Making {
    pub fn new(home: Home, machine: &Machine, template: &str) -> Option<Self> {
        let template = machine.templates.iter().find(|it| it.id == template)?;
        let of = Of::Template(template.id.clone());
        Some(Self::with(home, machine, of, template.memory, template.cpus))
    }

    pub fn resize(home: Home, machine: &Machine, vm: &str, copy: &CopyOf) -> Self {
        Self::with(home, machine, Of::Vm(vm.to_owned()), copy.memory, copy.cpus)
    }

    fn with(home: Home, machine: &Machine, of: Of, memory: u32, cpus: u32) -> Self {
        let (memory, cpus) = (TextEdit::new(gigabytes(memory)), TextEdit::new(cpus.to_string()));
        Self { home, machine: machine.id.clone(), of, name: TextEdit::default(), memory, cpus }
    }

    /// What is to be done, once all of it makes sense.
    fn act(&self) -> Option<MachineAct> {
        let memory = megabytes(&self.memory.text).filter(|it| MEMORY.contains(it))?;
        let cpus = self.cpus.text.trim().parse().ok().filter(|it| CPUS.contains(it))?;
        Some(match &self.of {
            Of::Vm(vm) => MachineAct::Resize { vm: vm.clone(), memory, cpus },
            Of::Template(template) => {
                let name = Some(self.name.text.trim().to_lowercase()).filter(|it| !it.is_empty());
                if name.as_ref().is_some_and(|it| !copy_name(it)) {
                    return None;
                }
                MachineAct::Copy { template: template.clone(), name, memory: Some(memory), cpus: Some(cpus) }
            }
        })
    }
}

impl App {
    fn make_copy(&mut self) {
        let Some(act) = self.hosts.making.as_ref().and_then(Making::act) else { return };
        if let Some(making) = self.hosts.making.take() {
            self.act_on_host(making.home, &making.machine, act);
        }
    }

    /// Asks again if a copy was not deleted because of the work in it. `false` if it is about something else.
    pub(super) fn copy_stays(&mut self, home: &Home, place: &str, failure: &Failure) -> bool {
        if !matches!(failure.reason, Some(Reason::WorkLeft | Reason::WorkUnseen)) {
            return false;
        }
        let Some((machine, vm)) = place.split_once('/') else { return false };
        // The first line says what follows.
        self.hosts.left = failure.message.lines().skip(1).map(str::to_owned).collect();
        let act = MachineAct::Delete { vm: vm.to_owned(), unsaved: true };
        self.hosts.asking = Some((home.clone(), machine.to_owned(), act));
        true
    }
}

type Pick = fn(&mut Making) -> &mut TextEdit;

fn field(key: &str, said: &TextEdit, name: &str, hint: &str, pick: Pick, look: &Look) -> El {
    let input = TextInput::new(said)
        .label(name)
        .placeholder(hint)
        .width(None)
        .on_edit(move |app: &mut App| match &mut app.hosts.making {
            Some(making) => pick(making),
            None => &mut app.list.search,
        })
        .on_submit(|app: &mut App, _| app.make_copy());
    let mut kit = look.theme.kit.clone();
    kit.c.text_faint = look.theme.t.placeholder;
    let input = input.build(&kit).key("field").w_full().sunk_line(look);
    let name = text(name.to_owned()).key("name").font(font::UI).color(look.theme.t.foreground).truncate();
    col().key(key.to_owned()).w(0.0).grow(1.0).child(name).child(input)
}

pub fn dialog(app: &App, making: &Making, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    let Some(now) = app.host(&making.home, &making.machine) else { return };
    let machine = &now.machine;
    let (title, why, act, name) = match &making.of {
        Of::Template(id) => {
            let Some(template) = machine.templates.iter().find(|it| it.id == *id) else { return };
            let hint = texts.copy_name_hint;
            let name = field("name", &making.name, texts.copy_name, hint, |it| &mut it.name, look);
            let title = texts.copy_new.replacen("{}", &template.name, 1);
            (title, texts.copy_new_why, texts.copy_make, Some(row().key("names").w_full().child(name)))
        }
        Of::Vm(id) => {
            let Some(vm) = machine.vms.iter().find(|it| it.id == *id) else { return };
            (texts.copy_resize_of.replacen("{}", &vm.name, 1), texts.copy_resize_why, texts.save, None)
        }
    };
    let size = row()
        .key("size")
        .w_full()
        .gap(12.0)
        .child(field("memory", &making.memory, texts.copy_memory, "8", |it| &mut it.memory, look))
        .child(field("cpus", &making.cpus, texts.copy_cpus, "4", |it| &mut it.cpus, look));
    // How much there is to give.
    let host = now.seen.as_ref().and_then(|it| it.host.as_ref());
    let free = host.and_then(|it| it.used.memory_free).map(|it| {
        let said = texts.copy_free.replacen("{}", &format!("{:.0}", it as f64 / f64::from(1 << 30)), 1);
        text(said).key("free").w_full().font(font::SMALL).color(look.theme.t.muted_foreground).wrap()
    });
    let body = col().w_full().gap(14.0).children(name).child(size).children(free);
    let back = |app: &mut App| app.hosts.making = None;
    let cancel = Button::new(texts.cancel).kind(Kind::Ghost).build(look, back).key("cancel");
    let go = Button::new(act).kind(Kind::Main).enabled(making.act().is_some());
    Sheet {
        key: "make-copy",
        title: &title,
        why,
        width: WIDTH,
        body: Some(body),
        buttons: vec![cancel, go.build(look, App::make_copy).key("act")],
        back,
    }
    .long(look, layer);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_is_typed_in_gigabytes() {
        assert_eq!(
            (gigabytes(8192), gigabytes(1536), gigabytes(20480)),
            ("8".into(), "1.5".into(), "20".into())
        );
        assert_eq!(
            (megabytes(" 8 "), megabytes("1,5"), megabytes("a"), megabytes("-1")),
            (Some(8192), Some(1536), None, None)
        );
    }
}
