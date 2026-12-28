//! The dialog that describes a machine: how it is reached and woken, its screen, and its virtual machines.

use std::f32::consts::FRAC_PI_2;

use crucible_kit::{Button, Kind, Look, Size, Sunk, Texts, working};
use crucible_proto::Call;
use crucible_proto::machine::{
    AGENT_COPIES, AGENT_MEMORY, AgentAccess, BROADCAST, KEEPS, LEAST, LIBVIRT, MachineSeen, RDP_PORT,
    VNC_PORT, WAKE_PORT, Wrong,
};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, LiveRegion, TextEdit, Tx, col, icon, row, spacer, text};
use rune_kit::{ControlSize, Switch, TextInput};

use super::copies::gigabytes;
use super::draft::{At, Field, Inside, ScreenAt, TemplateDraft, TemplateField, VmDraft, VmField, Word};
use super::overview::state;
use super::{Asked, Draft, State, Tested};
use crate::app::App;
use crate::secrets::Source;
use crate::settings::{List, secret_source as source};
use crate::sheet::Sheet;

const WIDTH: f32 = 576.0;
/// How wide a field for a port is, beside one field and beside two.
const PORT: f32 = 112.0;
const PORT_NARROW: f32 = 80.0;

impl App {
    /// The machine in the dialog, if it can be one, and how many others there are.
    fn drafted(&self) -> Option<Result<crucible_proto::machine::Machine, Wrong>> {
        let draft = self.hosts.editing.as_ref()?;
        let known = self.hosts.known.get(&draft.home).map(Vec::as_slice).unwrap_or_default();
        let others = known.iter().map(|it| it.machine.id.clone()).filter(|it| *it != draft.id);
        Some(draft.machine(&others.collect::<Vec<_>>()))
    }

    pub(super) fn save_host(&mut self) {
        if self.hosts.editing.as_ref().is_some_and(|it| it.saving) {
            return;
        }
        let Some(Ok(machine)) = self.drafted() else { return };
        self.send_draft(Call::SaveMachine { machine: Box::new(machine) }, Asked::Save);
        if let Some(draft) = &mut self.hosts.editing {
            draft.found(None);
            draft.saving = true;
        }
    }

    fn try_host(&mut self) {
        let Some(Ok(machine)) = self.drafted() else { return };
        self.send_draft(Call::TryMachine { machine: Box::new(machine) }, Asked::Test);
        if let Some(draft) = &mut self.hosts.editing {
            draft.found(Some(Tested::Running));
        }
    }

    fn send_draft(&self, call: Call, asked: Asked) {
        if let (Some(link), Some(draft)) = (&self.link, &self.hosts.editing) {
            link.hosts(draft.home.as_deref(), call, asked);
        }
    }

    pub(super) fn tested(&mut self, saved: bool, tested: Tested) {
        if let Some(draft) = &mut self.hosts.editing {
            draft.answered(saved, tested);
        }
    }

    fn change_vm(&mut self, at: usize, change: impl FnOnce(&mut VmDraft)) {
        if let Some(draft) = &mut self.hosts.editing
            && let Some(vm) = draft.vms.get_mut(at)
        {
            change(vm);
        }
    }
}

/// What to say about the first thing that cannot be used.
fn wrong(it: Wrong, texts: &Texts) -> &'static str {
    match it {
        Wrong::Id | Wrong::Name => texts.wrong_name,
        Wrong::Target => texts.wrong_target,
        Wrong::Key => texts.wrong_key,
        Wrong::Jump => texts.wrong_jump,
        Wrong::Mac => texts.wrong_mac,
        Wrong::Broadcast => texts.wrong_broadcast,
        Wrong::Libvirt => texts.wrong_libvirt,
        Wrong::ScreenHost => texts.wrong_screen_host,
        Wrong::VmName => texts.wrong_vm_name,
        Wrong::Domain => texts.wrong_domain,
        Wrong::GuestAddress => texts.wrong_guest_address,
        Wrong::GuestUser => texts.wrong_guest_user,
        Wrong::Password => texts.bad_secret_reference,
        Wrong::CopyName => texts.because_bad_vm_name,
        Wrong::Size => texts.wrong_size,
        Wrong::RdpUser => texts.wrong_rdp_user,
        Wrong::RdpPassword => texts.wrong_rdp_password,
        Wrong::Port => texts.wrong_port,
    }
}

struct Form<'a> {
    draft: &'a Draft,
    look: &'a Look,
}

impl Form<'_> {
    fn words(&self, said: &str) -> El {
        text(said.to_owned()).key("name").font(font::UI).color(self.look.theme.t.foreground).truncate()
    }

    fn note(&self, said: &str) -> El {
        let ink = self.look.theme.t.muted_foreground;
        text(said.to_owned()).key("note").w_full().font(font::SMALL).color(ink).wrap()
    }

    fn input(&self, at: At, name: &str, hint: &str) -> TextInput {
        TextInput::new(self.draft.shows(at))
            .label(name)
            .placeholder(hint)
            .width(None)
            .on_edit(move |app: &mut App| match app.hosts.editing.as_mut().and_then(|it| it.field(at)) {
                Some(field) => field,
                None => &mut app.list.search,
            })
            .on_submit(|app: &mut App, _| app.save_host())
    }

    fn drawn(&self, input: TextInput) -> El {
        let t = &self.look.theme.t;
        let mut kit = self.look.theme.kit.clone();
        kit.c.text_faint = t.placeholder;
        input.build(&kit).key("field").w_full().sunk_line(self.look)
    }

    /// A field right below its name. Fills what is left of its line.
    fn field(&self, key: &str, at: At, name: &str, hint: &str) -> El {
        let input = self.drawn(self.input(at, name, hint));
        col().key(key.to_owned()).w(0.0).grow(1.0).child(self.words(name)).child(input)
    }

    fn port(&self, key: &str, at: At, hint: &str, wide: f32) -> El {
        let name = self.look.texts.ssh_port;
        let input = self.drawn(self.input(at, name, hint));
        col().key(key.to_owned()).w(wide).child(self.words(name)).child(input)
    }

    /// Typed here, or read from a password manager.
    fn password(&self, app: &App, at: At, word: &Word, layer: &mut Vec<El>) -> El {
        let (texts, from) = (self.look.texts, &word.from);
        let is_rdp = matches!(at, At::Own(Field::RdpPassword) | At::Vm(_, VmField::RdpPassword));
        let (name, remove, of) = if is_rdp {
            (texts.rdp_password, texts.rdp_password_clear, "rdp")
        } else {
            (texts.vnc_password, texts.vnc_password_clear, "screen")
        };
        let store = from.store.as_deref();
        // The accounts of this computer are of no use to another one.
        let offered = store.is_some() || (self.draft.home.is_none() && source::offered(app, None));
        let picked = offered.then(|| {
            let choose = move |app: &mut App, store, _: &mut Tx| {
                if let Some(word) = app.hosts.editing.as_mut().and_then(|it| it.word(at)) {
                    word.from.store = store;
                }
            };
            let key = match at {
                At::Own(_) => format!("{of}-source"),
                At::Vm(vm, _) => format!("{of}-source-{vm}"),
                At::Template(at, _) => format!("{of}-source-template-{at}"),
            };
            source::pick(app, self.look, key, name, store, choose, layer)
        });
        let field = match store {
            Some(_) => self.place(at, name, from),
            None => {
                let hint = if word.kept { "••••••••" } else { texts.no_password };
                self.drawn(self.input(at, name, hint).secure())
            }
        };
        let is_empty = self.draft.shows(at).text.is_empty();
        let clear = (store.is_none() && (word.kept || !is_empty)).then(|| {
            Button::sign(&icons::X, remove)
                .kind(Kind::GhostDestructive)
                .build(self.look, move |app: &mut App| {
                    let Some(draft) = &mut app.hosts.editing else { return };
                    if let Some(word) = draft.word(at) {
                        word.kept = false;
                    }
                    if let Some(field) = draft.field(at) {
                        *field = TextEdit::default();
                    }
                })
                .key("clear")
        });
        let check = from.reference().filter(|it| self.draft.home.is_none() && it.is_fine());
        let check = check.map(|it| source::check(app, self.look, it, name));
        let input = row().key("field").w(0.0).grow(1.0).child(field);
        let line = row().key("line").w_full().gap(8.0).center_y().children(picked).child(input);
        let line = line.children(check).children(clear);
        col().key("password").w_full().gap(6.0).child(self.words(name)).child(line)
    }

    /// Where the password lies.
    fn place(&self, at: At, name: &str, from: &Source) -> El {
        let texts = self.look.texts;
        let input = TextInput::new(&from.place)
            .label(texts.secret_reference_of.replacen("{}", name, 1))
            .placeholder("op://vault/item/field")
            .width(None)
            .on_edit(move |app: &mut App| match app.hosts.editing.as_mut().and_then(|it| it.word(at)) {
                Some(word) => &mut word.from.place,
                None => &mut app.list.search,
            })
            .on_submit(|app: &mut App, _| app.save_host());
        self.drawn(input)
    }

    fn line(&self, key: &str, fields: Vec<El>) -> El {
        row().key(key.to_owned()).w_full().gap(12.0).children(fields)
    }

    /// Fields that belong together, below their name.
    fn part(&self, key: &str, name: &str, rows: Vec<El>) -> El {
        let name =
            text(name.to_owned()).key("title").font(font::UI_MEDIUM).color(self.look.theme.t.foreground);
        col().key(key.to_owned()).w_full().gap(12.0).child(name).children(rows)
    }

    /// Something that few need, below its name once that is pressed.
    fn fold(
        &self,
        key: &str,
        name: &'static str,
        open: bool,
        press: fn(&mut Draft, usize),
        of: usize,
        inside: Vec<El>,
    ) -> El {
        let t = &self.look.theme.t;
        let arrow = icon(&icons::CHEVRON_RIGHT, 14.0).key("arrow").color(t.muted_foreground).a11y_hidden();
        let said = text(name).key("name").font(font::UI).color(t.muted_foreground);
        let head = row()
            .key("open")
            .h(size::TARGET)
            .gap(4.0)
            .center_y()
            .radius(size::SMALL_RADIUS)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(name)
            .expanded(open)
            .focusable(true)
            .focus_ring(2.0, 2.0, self.look.focus)
            .on_press(move |app: &mut App| {
                if let Some(draft) = &mut app.hosts.editing {
                    press(draft, of);
                }
            })
            .child(if open { arrow.rotate(FRAC_PI_2) } else { arrow })
            .child(said);
        let head = row().key("head").w_full().child(head);
        col().key(key.to_owned()).w_full().gap(10.0).child(head).children(inside)
    }

    fn options(&self) -> El {
        let (texts, open) = (self.look.texts, self.draft.options);
        let fields = open.then(|| {
            let first = vec![
                self.field("key", At::Own(Field::Key), texts.identity_file, texts.identity_usual),
                self.port("port", At::Own(Field::Port), texts.port_usual, PORT),
            ];
            let jump = self.field("jump", At::Own(Field::Jump), texts.jump_host, texts.no_jump_host);
            let room = row().key("room").w(PORT);
            vec![self.line("first", first), self.line("second", vec![jump, room])]
        });
        let press = |draft: &mut Draft, _| draft.options = !draft.options;
        self.fold("options", texts.ssh_options, open, press, 0, fields.unwrap_or_default())
    }

    /// How the user signs in to a desktop of their own, of this virtual machine or of the machine itself.
    fn sign_in(&self, app: &App, vm: Option<usize>, layer: &mut Vec<El>) -> El {
        let texts = self.look.texts;
        let (fields, word, open, has_ssh) = match vm {
            None => {
                let fields = [Field::RdpUser, Field::RdpPort, Field::RdpPassword].map(At::Own);
                (fields, &self.draft.rdp, self.draft.signs_in, true)
            }
            Some(at) => {
                let it = &self.draft.vms[at];
                let fields = [VmField::RdpUser, VmField::RdpPort, VmField::RdpPassword];
                (fields.map(|it| At::Vm(at, it)), &it.rdp, it.signs_in, it.inside != Inside::Nothing)
            }
        };
        let inside = open.then(|| {
            let hint = if has_ssh { texts.as_ssh_user } else { "" };
            let port = RDP_PORT.to_string();
            let who = vec![
                self.field("user", fields[0], texts.rdp_user, hint),
                self.port("port", fields[1], &port, PORT_NARROW),
            ];
            vec![self.line("who", who), self.password(app, fields[2], word, layer), self.note(texts.rdp_why)]
        });
        let press: fn(&mut Draft, usize) = match vm {
            None => |draft, _| draft.signs_in = !draft.signs_in,
            Some(_) => |draft, at| {
                if let Some(vm) = draft.vms.get_mut(at) {
                    vm.signs_in = !vm.signs_in;
                }
            },
        };
        self.fold("sign-in", texts.rdp_sign_in, open, press, vm.unwrap_or(0), inside.unwrap_or_default())
    }

    fn vm(&self, app: &App, at: usize, vm: &VmDraft, layer: &mut Vec<El>) -> El {
        let (t, texts) = (&self.look.theme.t, self.look.texts);
        let of = |it| At::Vm(at, it);
        let remove = Button::sign(&icons::X, texts.vm_remove)
            .kind(Kind::GhostMuted)
            .build(self.look, move |app: &mut App| {
                if let Some(draft) = app.hosts.editing.as_mut().filter(|it| at < it.vms.len()) {
                    draft.vms.remove(at);
                }
            })
            .key("remove");
        let names = vec![
            self.field("name", of(VmField::Name), texts.name, "Windows 11"),
            self.field("domain", of(VmField::Domain), texts.libvirt_domain, "win11"),
            col().key("end").pt(23.0).child(remove),
        ];
        let inside = List {
            key: format!("guest-{at}").into(),
            name: texts.guest_access,
            choices: &[texts.guest_none, texts.guest_windows, texts.guest_linux],
            chosen: Inside::ALL.iter().position(|it| *it == vm.inside),
            wide: 192.0,
            picture: None,
        };
        let inside = inside.build(app, self.look, layer, move |app, chosen, _| {
            app.change_vm(at, |it| it.inside = Inside::ALL[chosen]);
        });
        let screen = List {
            key: format!("screen-{at}").into(),
            name: texts.screen_access,
            choices: &[texts.screen_find, texts.screen_libvirt, texts.screen_guest],
            chosen: ScreenAt::ALL.iter().position(|it| *it == vm.screen),
            wide: 224.0,
            picture: None,
        };
        let screen = screen.build(app, self.look, layer, move |app, chosen, _| {
            app.change_vm(at, |it| it.screen = ScreenAt::ALL[chosen]);
        });
        let mut rows = vec![self.line("names", names), row().key("inside").child(inside)];
        if vm.inside != Inside::Nothing {
            let ways = vec![
                self.field("address", of(VmField::Address), texts.guest_address, texts.as_libvirt),
                self.field("user", of(VmField::User), texts.guest_user, texts.as_ssh),
                self.port("port", of(VmField::Port), "22", PORT_NARROW),
            ];
            let key = self.field("key", of(VmField::Key), texts.identity_file, texts.identity_usual);
            let why =
                if vm.inside == Inside::Windows { texts.guest_windows_why } else { texts.guest_linux_why };
            let guest = [self.line("ways", ways), self.line("keys", vec![key]), self.note(why)];
            rows.push(col().key("guest").w_full().gap(12.0).children(guest));
        }
        rows.push(row().key("screen").child(screen));
        if vm.screen != ScreenAt::Found {
            let guest = vm.screen == ScreenAt::Guest;
            let (host, port, why) = if guest {
                (texts.through_guest, VNC_PORT.to_string(), texts.screen_guest_why)
            } else {
                (texts.as_libvirt, texts.port_auto.to_owned(), texts.screen_libvirt_why)
            };
            let place = vec![
                self.field("host", of(VmField::ScreenHost), texts.vnc_host, host),
                self.port("port", of(VmField::ScreenPort), &port, PORT_NARROW),
            ];
            let password = self.password(app, of(VmField::ScreenPassword), &vm.vnc, layer);
            let shown = [self.line("place", place), password, self.note(why)];
            rows.push(col().key("shown").w_full().gap(12.0).children(shown));
        }
        rows.push(self.sign_in(app, Some(at), layer));
        col()
            .key(format!("vm-{at}"))
            .w_full()
            .padding(13.0)
            .gap(12.0)
            .radius(size::CONTROL_RADIUS)
            .border(1.0, t.border.alpha(t.border.a * 0.6))
            .children(rows)
    }

    fn template(&self, at: usize) -> El {
        let (t, texts) = (&self.look.theme.t, self.look.texts);
        let of = |it| At::Template(at, it);
        let remove = Button::sign(&icons::X, texts.template_remove)
            .kind(Kind::GhostMuted)
            .build(self.look, move |app: &mut App| {
                if let Some(draft) = app.hosts.editing.as_mut().filter(|it| at < it.templates.len()) {
                    draft.templates.remove(at);
                }
            })
            .key("remove");
        let names = vec![
            self.field("name", of(TemplateField::Name), texts.name, "Bob"),
            self.field("domain", of(TemplateField::Domain), texts.libvirt_domain, "bob"),
            col().key("end").pt(23.0).child(remove),
        ];
        let ways = vec![
            self.field("user", of(TemplateField::User), texts.guest_user, texts.as_ssh),
            self.field("key", of(TemplateField::Key), texts.identity_file, texts.identity_usual),
        ];
        let called = self.field("names", of(TemplateField::Names), texts.template_names, "rob, robin, bobby");
        let size = vec![
            self.field("memory", of(TemplateField::Memory), texts.copy_memory, "8"),
            self.field("cpus", of(TemplateField::Cpus), texts.copy_cpus, "4"),
            self.field("least", of(TemplateField::Least), texts.copy_least, &gigabytes(LEAST)),
        ];
        let rows = [
            self.line("first", names),
            self.line("ways", ways),
            self.line("called", vec![called]),
            self.line("size", size),
            self.switch(
                "renews",
                [texts.template_renews, texts.template_renews_why],
                self.draft.templates[at].renews,
                move |draft| {
                    if let Some(it) = draft.templates.get_mut(at) {
                        it.renews = !it.renews;
                    }
                },
            ),
        ];
        col()
            .key(format!("template-{at}"))
            .w_full()
            .padding(13.0)
            .gap(12.0)
            .radius(size::CONTROL_RADIUS)
            .border(1.0, t.border.alpha(t.border.a * 0.6))
            .children(rows)
    }

    fn templates(&self) -> El {
        let texts = self.look.texts;
        let mut rows = vec![self.note(texts.templates_why)];
        rows.extend((0..self.draft.templates.len()).map(|at| self.template(at)));
        let add = Button::new(texts.template_add)
            .kind(Kind::Outline)
            .size(Size::Sm)
            .glyph(&icons::PLUS)
            .build(self.look, |app: &mut App| {
                if let Some(draft) = &mut app.hosts.editing {
                    draft.templates.push(TemplateDraft::new());
                }
            })
            .key("add-template");
        rows.push(row().key("add").w_full().child(add).child(spacer()));
        if !self.draft.templates.is_empty() {
            let usual = gigabytes(KEEPS);
            let keeps = self.field("keeps", At::Own(Field::Keeps), texts.host_keeps, &usual);
            rows.push(self.line("keeps", vec![keeps]));
        }
        self.part("templates", texts.templates, rows)
    }

    fn switch(
        &self,
        key: &'static str,
        said: [&str; 2],
        on: bool,
        then: impl Fn(&mut Draft) + 'static,
    ) -> El {
        let [name, why] = said;
        let switch = Switch::new(on)
            .key("switch")
            .label(name)
            .hide_label()
            .control_size(ControlSize::Regular)
            .on_toggle(move |app: &mut App| {
                if let Some(draft) = &mut app.hosts.editing {
                    then(draft);
                }
            })
            .build(&self.look.theme.kit)
            .min_h(size::TARGET)
            // Beside the name, although there is more to hit than is seen.
            .my(-3.0);
        let words = col().key("words").w(0.0).grow(1.0).child(self.words(name)).child(self.note(why));
        row().key(key).w_full().items_start().gap(16.0).py(4.0).child(words).child(switch)
    }

    fn agents(&self) -> El {
        let (texts, may) = (self.look.texts, self.draft.agents);
        let AgentAccess { see, run, power, control, copies, .. } = may;
        // The last one is what they may do once this one is pressed.
        let rows = [
            ("see", texts.host_may_see, texts.host_may_see_why, see, AgentAccess { see: !see, ..may }),
            ("run", texts.host_may_run, texts.host_may_run_why, run, AgentAccess { run: !run, ..may }),
            (
                "power",
                texts.host_may_power,
                texts.host_may_power_why,
                power,
                AgentAccess { power: !power, ..may },
            ),
            (
                "control",
                texts.host_may_control,
                texts.host_may_control_why,
                control,
                AgentAccess { control: !control, ..may },
            ),
            (
                "copies",
                texts.host_may_copy,
                texts.host_may_copy_why,
                copies,
                AgentAccess { copies: !copies, ..may },
            ),
        ];
        let rows = rows.map(|(key, name, why, on, then)| {
            self.switch(key, [name, why], on, move |draft| draft.agents = then)
        });
        let most = copies.then(|| {
            let (count, memory) = (AGENT_COPIES.to_string(), gigabytes(AGENT_MEMORY));
            let fields = vec![
                self.field("count", At::Own(Field::MostCopies), texts.agent_copies_most, &count),
                self.field("memory", At::Own(Field::MostMemory), texts.agent_memory_most, &memory),
            ];
            let shares = self.switch(
                "shares",
                [texts.agent_shares, texts.agent_shares_why],
                may.shares,
                move |draft| draft.agents.shares = !may.shares,
            );
            col().key("limits").w_full().gap(8.0).child(self.line("most", fields)).child(shares)
        });
        let part = self.part("agents", texts.host_agents, vec![self.note(texts.host_agents_why)]);
        part.gap(8.0).children(rows).children(most)
    }

    /// What trying it brought, or what is still wrong.
    fn check(&self, ready: Result<(), Wrong>) -> El {
        let (t, texts) = (&self.look.theme.t, self.look.texts);
        let said = |it: &str| self.note(it).key("said").selectable(true);
        let bad = |it: &str| said(it).color(t.destructive_foreground).role("alert");
        let running = matches!(self.draft.result(), Some(Tested::Running));
        let result = match (self.draft.result(), ready) {
            (None, Err(it)) if self.draft.is_begun() => bad(wrong(it, texts)),
            (None, _) => said(texts.host_test_why),
            (Some(Tested::Running), _) => said(texts.host_testing),
            (Some(Tested::Failed(it)), _) => bad(&crate::reason::said(it, texts)),
            (Some(Tested::Seen(seen)), _) => self.found(seen),
        };
        let result = row().key("result").w(0.0).grow(1.0).live_region(LiveRegion::Polite).child(result);
        let test = Button::new(texts.host_test).kind(Kind::Outline).size(Size::Sm);
        let test = if running { test.before(working(self.look, t.muted_foreground)) } else { test };
        let test = test.enabled(ready.is_ok() && !running && !self.draft.saving);
        row()
            .key("check")
            .w_full()
            .min_h(50.0)
            .px(13.0)
            .py(11.0)
            .gap(12.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .border(1.0, t.border.alpha(t.border.a * 0.6))
            .child(result)
            .child(test.build(self.look, App::try_host).key("test"))
    }

    fn found(&self, seen: &MachineSeen) -> El {
        let texts = self.look.texts;
        let wakes = !self.draft.shows(At::Own(Field::Mac)).text.trim().is_empty();
        let system = seen.host.as_ref().map(|it| it.system.as_str()).unwrap_or_default();
        let detail = match (&seen.host, &seen.no_libvirt) {
            (None, _) => seen.why.clone().unwrap_or_default(),
            (Some(_), Some(why)) => format!("{system}. libvirt: {why}"),
            (Some(_), None) => format!("{system}, {}", (texts.vms_counted)(seen.vms.len())),
        };
        let mark = state(State::of_answer(seen, wakes), self.look);
        let detail = self.note(&detail).key("detail").wrap_anywhere().selectable(true);
        col().key("found").w_full().gap(2.0).child(mark).child(detail)
    }

    /// The virtual machines that were found, each to be added with a press.
    fn more_vms(&self) -> Option<El> {
        let (t, texts) = (&self.look.theme.t, self.look.texts);
        let found = self.draft.more_vms();
        if found.is_empty() {
            return None;
        }
        let words = text(texts.vms_found).key("words").font(font::SMALL).color(t.muted_foreground);
        let chips = found.into_iter().map(|domain| {
            let of = domain.to_owned();
            Button::new(domain)
                .kind(Kind::Outline)
                .size(Size::Xs)
                .glyph(&icons::PLUS)
                // What was found stays, so that the next one can be added too.
                .build(self.look, move |app: &mut App| {
                    if let Some(draft) = &mut app.hosts.editing {
                        draft.vms.push(VmDraft::found(&of));
                    }
                })
                .key(format!("found-{domain}"))
        });
        let chips: Vec<_> = chips.collect();
        Some(row().key("more-vms").w_full().gap(8.0).center_y().flex_wrap().child(words).children(chips))
    }
}

pub fn dialog(app: &App, draft: &Draft, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    let ready = app.drafted().map_or(Err(Wrong::Id), |it| it.map(drop));
    let form = Form { draft, look };
    let own = At::Own;
    let names = vec![
        form.field("name", own(Field::Name), texts.name, texts.host_name_hint),
        form.field("target", own(Field::Target), texts.ssh_target, texts.ssh_target_hint),
    ];
    let wake = vec![
        form.field("mac", own(Field::Mac), texts.mac_address, "00:00:5E:00:53:01"),
        form.field("broadcast", own(Field::Broadcast), texts.broadcast_address, BROADCAST),
        form.port("port", own(Field::WakePort), &WAKE_PORT.to_string(), PORT_NARROW),
    ];
    let screen = vec![
        form.field("host", own(Field::ScreenHost), texts.vnc_host, "127.0.0.1"),
        form.port("port", own(Field::ScreenPort), texts.port_auto, PORT),
    ];
    let libvirt = form.field("libvirt", own(Field::Libvirt), texts.libvirt_uri, LIBVIRT);
    let mut vms = vec![form.line("libvirt", vec![libvirt])];
    // Its lists open above the dialog.
    let mut above = Vec::new();
    let entered = draft.vms.iter().enumerate().filter(|it| it.1.copy.is_none());
    vms.extend(entered.map(|(at, it)| form.vm(app, at, it, &mut above)));
    let add = Button::new(texts.vm_add)
        .kind(Kind::Outline)
        .size(Size::Sm)
        .glyph(&icons::PLUS)
        .build(look, |app: &mut App| {
            if let Some(draft) = &mut app.hosts.editing {
                draft.vms.push(VmDraft::default());
            }
        })
        .key("add-vm");
    vms.push(row().key("add").w_full().child(add).child(spacer()));
    let password = form.password(app, own(Field::ScreenPassword), &draft.vnc, &mut above);
    let sign_in = form.sign_in(app, None, &mut above);
    let body = col()
        .w_full()
        .gap(16.0)
        .child(col().key("way").w_full().gap(14.0).child(form.line("names", names)).child(form.options()))
        .child(form.part(
            "wake",
            "Wake-on-LAN",
            vec![form.line("ways", wake), form.note(texts.wake_on_lan_why)],
        ))
        .child(form.part(
            "desktop",
            texts.host_desktop,
            vec![form.line("place", screen), password, form.note(texts.host_desktop_why), sign_in],
        ))
        .child(form.part("vms", texts.virtual_machines, vms))
        .child(form.templates())
        .child(form.agents())
        .child(form.check(ready))
        .children(form.more_vms());
    let back = |app: &mut App| app.hosts.editing = None;
    let cancel = Button::new(texts.cancel).kind(Kind::Outline).build(look, back).key("cancel");
    let save = Button::new(texts.host_save).kind(Kind::Main).enabled(ready.is_ok() && !draft.saving);
    Sheet {
        key: "edit-host",
        title: if draft.id.is_empty() { texts.host_add } else { texts.host_edit },
        why: texts.host_why,
        width: WIDTH,
        body: Some(body),
        buttons: vec![cancel, save.build(look, App::save_host).key("act")],
        back,
    }
    .long(look, layer);
    layer.extend(above);
}
