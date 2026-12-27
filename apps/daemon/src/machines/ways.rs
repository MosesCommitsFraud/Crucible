//! What is said to a machine: the calls of `ssh` that reach it and its virtual machines, and the scripts that run there.
//! The descriptions were checked by [`Machine::wrong`], so nothing in them ends up as an option or a command.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use crucible_proto::machine::{KEEPS, LIBVIRT, Machine, MachineVm, Moved, SshWay, VmPower};

/// A call of `ssh` without the command it runs there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Way {
    pub options: Vec<String>,
    pub target: String,
}

impl Way {
    /// All arguments after `ssh`, for `command` or, without one, with these `options` more.
    pub fn call(&self, options: &[&str], command: Option<&str>) -> Vec<String> {
        let mut call = self.options.clone();
        call.extend(options.iter().map(|it| (*it).to_owned()));
        call.extend(["--".to_owned(), self.target.clone()]);
        call.extend(command.map(str::to_owned));
        call
    }

    /// All arguments after `scp` that send `files` of the current folder.
    pub fn send(&self, files: &[&str], to: &str) -> Vec<String> {
        // It writes the port in capitals, and in small letters that times are kept.
        let own = self.options.iter().map(|it| if it == "-p" { "-P".to_owned() } else { it.clone() });
        let mut call: Vec<String> = ["-p", "-q"].map(str::to_owned).into_iter().chain(own).collect();
        call.push("--".into());
        call.extend(files.iter().map(|it| (*it).to_owned()));
        call.push(format!("{}:{to}", self.target));
        call
    }
}

fn common(patience: u32) -> Vec<String> {
    let options = [
        "BatchMode=yes".to_owned(),
        format!("ConnectTimeout={patience}"),
        // An entry in the SSH settings may start a program of its own there.
        "RemoteCommand=none".into(),
        "RequestTTY=no".into(),
        "ForwardAgent=no".into(),
        "ServerAliveInterval=15".into(),
        "ServerAliveCountMax=3".into(),
    ];
    options.into_iter().flat_map(|it| ["-o".to_owned(), it]).collect()
}

fn named(ssh: &SshWay) -> Vec<String> {
    let mut options = Vec::new();
    options.extend(ssh.port.into_iter().flat_map(|it| ["-p".to_owned(), it.to_string()]));
    options.extend(ssh.key.iter().flat_map(|it| ["-i".to_owned(), it.clone()]));
    options.extend(ssh.jump.iter().flat_map(|it| ["-J".to_owned(), it.clone()]));
    options
}

/// `patience` in seconds is how long a connection may take.
pub fn machine(it: &Machine, patience: u32) -> Way {
    let mut options = common(patience);
    options.extend(named(&it.ssh));
    Way { options, target: it.ssh.target.clone() }
}

/// The SSH server of a guest, reached through its machine, so that the guest opens no port to anyone else. `found` is
/// the address libvirt reports, for a guest without one of its own.
pub fn guest(it: &Machine, vm: &MachineVm, found: Option<&str>, patience: u32) -> Option<Way> {
    // An address and a name are given to the next copy once one is deleted, so each is known by when it was made.
    let own = vm.copy.as_ref().map(|copy| {
        let alias = format!("HostKeyAlias=crucible-{}-{}-{}", it.id, vm.domain, copy.made);
        let options = [alias.as_str(), "StrictHostKeyChecking=accept-new", "UpdateHostKeys=no"];
        options.iter().flat_map(|it| ["-o".to_owned(), (*it).to_owned()]).collect::<Vec<_>>()
    });
    way_in(it, vm, found, patience, own.unwrap_or_default())
}

/// The same for a copy that still has the key of its template, which nobody has to remember.
pub fn new_guest(it: &Machine, vm: &MachineVm, found: Option<&str>, patience: u32) -> Option<Way> {
    let known = ["-o", "StrictHostKeyChecking=no", "-o", "UserKnownHostsFile=/dev/null"];
    way_in(it, vm, found, patience, known.map(str::to_owned).to_vec())
}

fn way_in(
    it: &Machine,
    vm: &MachineVm,
    found: Option<&str>,
    patience: u32,
    known: Vec<String>,
) -> Option<Way> {
    let guest = vm.guest.as_ref()?;
    let address = guest.address.as_deref().or(found)?;
    let mut proxy: Vec<String> =
        ["ssh", "-o", "BatchMode=yes", "-o"].map(str::to_owned).into_iter().collect();
    proxy.push(format!("ConnectTimeout={patience}"));
    proxy.extend(named(&it.ssh));
    proxy.extend(["-W".to_owned(), "%h:%p".into(), "--".into(), it.ssh.target.clone()]);
    // A shell reads this line, or on Windows what splits a command line. Double quotes keep a path whole for both.
    let plain = |it: &str| it.bytes().all(|it| it.is_ascii_alphanumeric() || b"_@%+=:,./\\-".contains(&it));
    let proxy: Vec<_> =
        proxy.iter().map(|it| if plain(it) { it.clone() } else { format!("\"{it}\"") }).collect();
    let mut options = common(patience);
    options.extend(known);
    options.extend(["-o".to_owned(), format!("ProxyCommand={}", proxy.join(" "))]);
    options.extend(guest.port.into_iter().flat_map(|it| ["-p".to_owned(), it.to_string()]));
    options.extend(guest.key.iter().flat_map(|it| ["-i".to_owned(), it.clone()]));
    let target = guest.user.as_ref().map_or(address.to_owned(), |it| format!("{it}@{address}"));
    Some(Way { options, target })
}

/// In single quotes, for a shell on Linux.
pub fn quoted(it: &str) -> String {
    format!("'{}'", it.replace('\'', "'\\''"))
}

fn virsh(it: &Machine) -> String {
    format!("virsh -c {}", quoted(it.libvirt.as_deref().unwrap_or(LIBVIRT)))
}

/// Prints the ports that VNC servers listen on, told by how they greet. A port in `known` is not asked again: such a
/// server counts a greeting without a sign-in as a failed one, and some lock everybody out after a few.
fn vnc(known: &[u16]) -> String {
    let known: Vec<_> = known.iter().map(u16::to_string).collect();
    let known = known.join(" ");
    format!(
        r#"for p in $(ss -Hltn 2>/dev/null | awk '{{n=split($4,a,":"); p=a[n]; if (p>=5900 && p<=5999) print p}}' | sort -nu); do
  case " {known} " in *" $p "*) echo "vnc|$p"; continue;; esac
  g=$(timeout 2 bash -c "exec 3<>/dev/tcp/127.0.0.1/$p && head -c 4 <&3" 2>/dev/null); [ "$g" = "RFB " ] && echo "vnc|$p"
done
"#
    )
}

const CARDS: &str = "name,utilization.gpu,memory.used,memory.total,temperature.gpu";
const TIMES: &str =
    r#"awk '/^cpu /{t=0; for(n=2;n<=9;n++) t+=$n; print t, $5+$6; exit}' /proc/stat 2>/dev/null"#;

/// Prints what memory, disk, graphics cards and processors do. `between` runs while the processors are watched.
fn used(between: &str) -> String {
    format!(
        r#"[ -r /proc/meminfo ] && awk '/^MemTotal:/{{t=$2}} /^MemAvailable:/{{a=$2}} END{{printf "mem|%.0f|%.0f\n", t*1024, a*1024}}' /proc/meminfo
df -Pk / 2>/dev/null | awk 'NR==2{{printf "disk|%.0f|%.0f\n", $2*1024, $4*1024}}'
command -v nvidia-smi >/dev/null 2>&1 && nvidia-smi --query-gpu={CARDS} --format=csv,noheader,nounits 2>/dev/null | sed 's/^/nvidia|/'
for d in /sys/class/drm/card[0-9]*/device; do
  [ -r "$d/gpu_busy_percent" ] && echo "amd|$(cat "$d/gpu_busy_percent")|$(cat "$d/mem_info_vram_used" 2>/dev/null)|$(cat "$d/mem_info_vram_total" 2>/dev/null)"
done
cpu0=$({TIMES})
{between}sleep 0.7
cpu1=$({TIMES})
echo "cpu|$(getconf _NPROCESSORS_ONLN 2>/dev/null)|$(echo "$cpu0 $cpu1" | awk 'NF==4 && $3>$1 {{printf "%.1f", 100*(1-($4-$2)/($3-$1))}}')"
"#
    )
}

/// The first address of the newer or older kind that libvirt knows: from its own DHCP, else from the network.
fn address(it: &Machine, domain: &str) -> String {
    let from = |source: &str| format!("{} domifaddr --source {source} {domain} 2>/dev/null", virsh(it));
    format!(
        r#"{{ {}; {}; }} | awk '$3=="ipv4"{{split($4,a,"/"); print a[1]; exit}}'"#,
        from("lease"),
        from("arp")
    )
}

/// Everything a look at a machine asks, in one go. Each answer is a line that starts with what it is about, so a program
/// that is not there only leaves its line out.
pub fn look(it: &Machine, known: &[u16]) -> String {
    let virsh = virsh(it);
    let sample = |at: u8| {
        format!(
            r#"[ "$vms" = ok ] && {{ echo "domtime|{at}|$(date +%s%N)"; {virsh} domstats --cpu-total --vcpu --balloon 2>/dev/null | sed -n "s/^ *//; /^Domain:/p; /^cpu.time=/p; /^vcpu.current=/p; /^balloon.\(current\|unused\|usable\)=/p" | sed 's/^/dom|{at}|/'; }}
"#
        )
    };
    let address = address(it, "\"$d\"");
    format!(
        r#"export LC_ALL=C
echo "host|$(hostname 2>/dev/null)"
[ -r /etc/os-release ] && . /etc/os-release; echo "os|${{PRETTY_NAME:-$(uname -s)}}"
[ -r /proc/uptime ] && echo "up|$(cut -d. -f1 /proc/uptime)"
vms=no
if command -v virsh >/dev/null 2>&1; then
  if out=$({virsh} list --all 2>&1); then
    vms=ok; echo "virsh|ok"
    printf '%s\n' "$out" | awk 'NR>2 && NF>=3 {{sub(/^ +/, ""); if (split($0, c, /  +/) > 2) {{print "vm|" c[2] "|" c[3]; next}} name=$2; $1=""; $2=""; sub(/^ +/, ""); print "vm|" name "|" $0}}'
    {virsh} list --name 2>/dev/null | while IFS= read -r d; do
      [ -n "$d" ] || continue
      a=$({address}); [ -n "$a" ] && echo "addr|$d|$a"
      v=$({virsh} domdisplay --type vnc "$d" 2>/dev/null | head -n 1); [ -n "$v" ] && echo "vmvnc|$d|$v"
    done
  else echo "virsh|error|$(printf %s "$out" | head -n 1)"; fi
else echo "virsh|missing"; fi
{}{}{}exit 0
"#,
        vnc(known),
        used(&sample(0)),
        sample(1)
    )
}

/// What a guest with Linux says about itself.
pub fn look_inside(known: &[u16]) -> String {
    format!("export LC_ALL=C\n{}{}exit 0\n", vnc(known), used(""))
}

/// The same for Windows, as a command rather than a script on the way in.
pub fn look_inside_windows() -> String {
    let script = format!(
        r#"$o=Get-CimInstance Win32_OperatingSystem
'mem|{{0}}|{{1}}' -f ([int64]$o.TotalVisibleMemorySize*1024),([int64]$o.FreePhysicalMemory*1024)
$d=Get-CimInstance Win32_LogicalDisk -Filter "DeviceID='$($env:SystemDrive)'"
'disk|{{0}}|{{1}}' -f $d.Size,$d.FreeSpace
$c=@(Get-CimInstance Win32_Processor)
'cpu|{{0}}|{{1}}' -f $env:NUMBER_OF_PROCESSORS,[int]($c|Measure-Object LoadPercentage -Average).Average
[Net.NetworkInformation.IPGlobalProperties]::GetIPGlobalProperties().GetActiveTcpListeners()|?{{$_.Port -ge 5900 -and $_.Port -le 5999}}|%{{"vnc|$($_.Port)"}}
if(Get-Command nvidia-smi -ErrorAction SilentlyContinue){{nvidia-smi --query-gpu={CARDS} --format=csv,noheader,nounits|%{{"nvidia|$_"}}}}"#
    );
    powershell(&script)
}

/// A script for Windows as one word, so that it means the same to whatever shell the guest's SSH server starts.
pub fn powershell(script: &str) -> String {
    let script = format!("$ProgressPreference='SilentlyContinue'\n{script}");
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    format!(
        "powershell -NoProfile -NonInteractive -OutputFormat Text -EncodedCommand {}",
        STANDARD.encode(bytes)
    )
}

/// Said once all virtual machines are down and the machine is about to go.
pub const GOING: &str = "crucible-going";
/// How long the virtual machines may take to go down, in seconds.
pub const VMS_GO: u32 = 120;

/// Shuts the running virtual machines down, waits for them, and only then the machine. It stays on if one of them does
/// not go down, because pulling its plug may break its disk.
pub fn power(it: &Machine, restart: bool) -> String {
    let (virsh, how) = (virsh(it), if restart { "reboot" } else { "poweroff" });
    format!(
        r#"export LC_ALL=C
running() {{ {virsh} list --name 2>/dev/null | sed '/^$/d'; }}
if command -v virsh >/dev/null 2>&1; then
  running | while IFS= read -r d; do {virsh} shutdown "$d" >/dev/null 2>&1; done
  i=0
  while [ -n "$(running)" ] && [ $i -lt {VMS_GO} ]; do sleep 1; i=$((i + 1)); done
  left=$(running)
  [ -z "$left" ] || {{ echo "Still running: $(echo "$left" | tr "\n" " ")" >&2; exit 7; }}
fi
echo {GOING}
sudo -n systemctl {how} 2>/dev/null || systemctl --no-ask-password {how}
"#
    )
}

pub fn act(it: &Machine, vm: &MachineVm, act: VmPower) -> String {
    let act = match act {
        VmPower::Start | VmPower::StartSharing => "start",
        VmPower::ShutDown => "shutdown",
        VmPower::Reboot => "reboot",
        VmPower::PowerOff => "destroy",
    };
    format!("{} {act} {}", virsh(it), quoted(&vm.domain))
}

/// Who else has memory on a machine, for one that needs some.
#[derive(Clone, Debug, Default)]
pub struct Room {
    others: Vec<String>,
    /// Whether they may give it up now. Otherwise it is only said which could.
    pub share: bool,
}

impl Room {
    /// All copies but this one. An agent only gets memory of those that agents made, unless the user lets it have more.
    pub fn beside(it: &Machine, vm: Option<&str>, by_agent: bool, share: bool) -> Self {
        let other = |of: &MachineVm| {
            let copy = of.copy.as_ref().filter(|it| it.ready && vm != Some(&of.id))?;
            let gives = !copy.reserved && (!by_agent || copy.by_agent || it.agents.shares);
            let gives = if gives { "yes" } else { "no" };
            Some(format!("{}:{}:{}:{gives}", of.domain, copy.keeps(), copy.wants()))
        };
        Self { others: it.vms.iter().filter_map(other).collect(), share }
    }
}

/// Makes, starts, resizes or deletes a copy of a template, as `what` says.
pub fn copies(it: &Machine, vm: &MachineVm, what: &str, room: &Room) -> String {
    let copy = vm.copy.clone().unwrap_or_default();
    let template = it.templates.iter().find(|it| it.id == copy.template);
    let template = template.map(|it| it.domain.as_str()).unwrap_or_default();
    format!(
        "export LC_ALL=C\nv() {{ {} \"$@\"; }}\nname={} template={} memory={} cpus={} keeps={} share={} \
         others={}\n{}{what}\n",
        virsh(it),
        quoted(&vm.domain),
        quoted(template),
        copy.memory,
        copy.cpus,
        it.keeps.unwrap_or(KEEPS),
        if room.share { "yes" } else { "no" },
        quoted(&room.others.join(" ")),
        include_str!("copies.sh")
    )
}

/// What a copy does to get a name and keys of its own, and what it says then.
pub fn rename(name: &str) -> (String, String) {
    let script = format!(
        "Remove-Item \"$env:ProgramData\\ssh\\ssh_host_*\"\nRename-Computer -NewName {} -Force -WarningAction \
         SilentlyContinue\nif($?){{'{GOING}'; shutdown /r /t 1}}",
        name.to_uppercase()
    );
    (script, GOING.into())
}

/// Says the name that it has since it started, and what that has to be.
pub fn renamed(name: &str) -> (String, String) {
    ("\"name|$env:COMPUTERNAME|\"".into(), format!("name|{}|", name.to_uppercase()))
}

/// Prints the folders with work that is not on any server, of all repositories in the home folder of a Windows and their
/// worktrees. Not what is in the folder `$f` as long as its commit is `$h`, which is somewhere else as well.
const WORK: &str = r#"[Console]::OutputEncoding=[Text.Encoding]::UTF8
$all=Get-ChildItem $HOME -Directory -Recurse -Depth 3 -Force -Filter .git -ErrorAction SilentlyContinue|%{$r=$_.Parent.FullName
$not='--not','--remotes'
if($h){git -C $r cat-file -e "$h^{commit}" 2>$null;if($?){$not+=$h}}
if(git -C $r log --branches @not --oneline -n 1 2>$null){$r}
git -C $r worktree list --porcelain 2>$null|?{$_ -like 'worktree *'}|%{$t=$_.Substring(9).Replace('/','\')
if(!$h -or $t -ne $f -or (git -C $t rev-parse HEAD 2>$null) -ne $h){if(git -C $t status --porcelain 2>$null){$t}}}}
$all|select -Unique|%{"work|$_"}
'looked'"#;

/// The same, where `moved` went to another computer.
pub fn work(moved: Option<&Moved>) -> String {
    let is_commit = |it: &&Moved| it.head.len() >= 40 && it.head.bytes().all(|it| it.is_ascii_hexdigit());
    let (folder, head) =
        moved.filter(is_commit).map_or(("", ""), |it| (it.folder.as_str(), it.head.as_str()));
    format!("$f={};$h='{head}'\n{WORK}", super::remote::single(folder))
}

/// The address of a virtual machine that runs, for one the user gave none.
pub fn address_of(it: &Machine, vm: &MachineVm) -> String {
    address(it, &quoted(&vm.domain))
}

/// Where libvirt shows the screen of a virtual machine.
pub fn display(it: &Machine, vm: &MachineVm) -> String {
    format!("{} domdisplay --type vnc {}", virsh(it), quoted(&vm.domain))
}

/// Prints the picture that libvirt takes of the screen of a virtual machine, which needs no VNC server for that.
pub fn picture(it: &Machine, vm: &MachineVm) -> String {
    let (virsh, domain) = (virsh(it), quoted(&vm.domain));
    format!(
        r#"export LC_ALL=C
f=$(mktemp) || exit 1
{virsh} screenshot {domain} --file "$f" >/dev/null || {{ rm -f "$f"; exit 3; }}
cat "$f"; code=$?; rm -f "$f"; exit $code"#
    )
}

#[cfg(test)]
mod tests {
    use crucible_proto::machine::{CopyOf, Guest, Template};

    use super::*;

    fn server() -> Machine {
        Machine {
            ssh: SshWay {
                target: "anna@server".into(),
                port: Some(2222),
                key: Some("C:/Users/me/a key".into()),
                jump: Some("gate".into()),
            },
            ..Machine::default()
        }
    }

    #[test]
    fn a_machine_is_reached_as_the_user_described_it_and_never_asks() {
        let call = machine(&server(), 5).call(&[], Some("true"));
        let tail: Vec<_> = call.iter().skip(14).map(String::as_str).collect();
        assert_eq!(
            tail,
            ["-p", "2222", "-i", "C:/Users/me/a key", "-J", "gate", "--", "anna@server", "true"]
        );
        assert!(call.contains(&"BatchMode=yes".into()) && call.contains(&"RemoteCommand=none".into()));
        let through = machine(&server(), 5).call(&["-W", "127.0.0.1:5900"], None);
        assert_eq!(through[through.len() - 4..], ["-W", "127.0.0.1:5900", "--", "anna@server"]);
    }

    #[test]
    fn work_that_moved_is_named_only_by_a_real_commit() {
        let first = |folder: &str, head: &str| {
            let moved = Moved { folder: folder.into(), head: head.into() };
            work(Some(&moved)).lines().next().unwrap().to_owned()
        };
        let head = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(first("C:\\it's", head), format!("$f='C:\\it''s';$h='{head}'"));
        assert_eq!(first("C:\\a", "'; exit"), "$f='';$h=''");
        assert!(work(None).starts_with("$f='';$h=''\n") && work(None).ends_with("'looked'"));
    }

    #[test]
    fn files_go_the_same_way_with_the_port_as_scp_writes_it() {
        let call = machine(&server(), 5).send(&["a.exe", "b.exe"], "C:/to/");
        assert_eq!(call[..2], ["-p", "-q"]);
        assert!(call.windows(2).any(|it| it == ["-P", "2222"]) && !call[2..].contains(&"-p".into()));
        assert_eq!(call[call.len() - 4..], ["--", "a.exe", "b.exe", "anna@server:C:/to/"]);
    }

    #[test]
    fn a_guest_is_reached_through_its_machine() {
        let vm = |guest| MachineVm { guest: Some(guest), ..MachineVm::default() };
        let it = vm(Guest { user: Some("anna".into()), port: Some(2200), ..Guest::default() });
        assert_eq!(guest(&server(), &it, None, 5), None);
        let way = guest(&server(), &it, Some("192.168.122.5"), 5).unwrap();
        assert_eq!(way.target, "anna@192.168.122.5");
        let proxy = way.options.iter().find(|it| it.starts_with("ProxyCommand=")).unwrap();
        assert_eq!(
            proxy,
            "ProxyCommand=ssh -o BatchMode=yes -o ConnectTimeout=5 -p 2222 -i \"C:/Users/me/a key\" -J gate -W \
             %h:%p -- anna@server"
        );
        let own = vm(Guest { address: Some("win".into()), ..Guest::default() });
        assert_eq!(guest(&server(), &own, Some("192.168.122.5"), 5).unwrap().target, "win");
    }

    #[test]
    fn what_the_user_named_is_only_a_word_in_the_scripts() {
        let mut it = server();
        it.libvirt = Some("qemu+ssh://it".into());
        let vm = MachineVm { domain: "it's;reboot".into(), ..MachineVm::default() };
        assert_eq!(act(&it, &vm, VmPower::PowerOff), r"virsh -c 'qemu+ssh://it' destroy 'it'\''s;reboot'");
        assert!(look(&it, &[5901]).contains(r#"case " 5901 " in"#));
        let taken = picture(&it, &vm);
        assert!(
            taken.contains(r#"virsh -c 'qemu+ssh://it' screenshot 'it'\''s;reboot' --file "$f""#),
            "{taken}"
        );
        // The machine only goes once its virtual machines are down.
        let power = power(&it, true);
        assert!(power.find("exit 7").unwrap() < power.find("systemctl reboot").unwrap());
        assert!(!power.contains("destroy"));
    }

    #[test]
    fn a_copy_is_known_by_when_it_was_made() {
        let mut it = server();
        it.id = "atlas".into();
        let template =
            |id: &str| Template { id: id.into(), domain: format!("{id}'s"), ..Template::default() };
        it.templates = vec![template("eve"), template("bob")];
        let copy = CopyOf { template: "bob".into(), made: 77, memory: 4096, cpus: 2, ..CopyOf::default() };
        let guest = Guest { windows: true, ..Guest::default() };
        let vm =
            MachineVm { domain: "rob".into(), guest: Some(guest), copy: Some(copy), ..MachineVm::default() };
        let way = guest_options(&guest_way(&it, &vm));
        assert!(
            way.contains("HostKeyAlias=crucible-atlas-rob-77 -o StrictHostKeyChecking=accept-new"),
            "{way}"
        );
        let way = guest_options(&new_guest(&it, &vm, Some("10.0.0.5"), 5));
        assert!(way.contains("UserKnownHostsFile=/dev/null") && !way.contains("HostKeyAlias"), "{way}");
        let script = copies(&it, &vm, "make", &Room::default());
        assert!(
            script.contains(
                "\nname='rob' template='bob'\\''s' memory=4096 cpus=2 keeps=2048 share=no others=''\n"
            ),
            "{script}"
        );
        assert!(script.ends_with("\n}\nmake\n"));
    }

    #[test]
    fn those_that_are_reserved_or_not_of_agents_keep_their_memory() {
        let copy = |id: &str, by_agent, reserved, ready| {
            let copy =
                CopyOf { memory: 8192, now: Some(6144), by_agent, reserved, ready, ..CopyOf::default() };
            MachineVm { id: id.into(), domain: id.into(), copy: Some(copy), ..MachineVm::default() }
        };
        let mut it = server();
        it.vms = vec![
            copy("rob", false, false, true),
            copy("bobby", true, false, true),
            copy("eve", true, true, true),
            copy("new", true, false, false),
        ];
        let others = |it: &Machine, by_agent| Room::beside(it, Some("bobby"), by_agent, true).others;
        assert_eq!(others(&it, false), ["rob:4096:6144:yes", "eve:4096:6144:no"]);
        assert_eq!(others(&it, true), ["rob:4096:6144:no", "eve:4096:6144:no"]);
        it.agents.shares = true;
        assert_eq!(others(&it, true), ["rob:4096:6144:yes", "eve:4096:6144:no"]);
        assert_eq!(Room::beside(&it, None, false, false).others.len(), 3);
    }

    fn guest_way(it: &Machine, vm: &MachineVm) -> Option<Way> {
        guest(it, vm, Some("10.0.0.5"), 5)
    }

    fn guest_options(way: &Option<Way>) -> String {
        way.as_ref().unwrap().options.join(" ")
    }

    #[test]
    fn a_script_for_windows_is_one_word() {
        assert!(powershell("'a b'").split(' ').count() == 7);
    }
}
