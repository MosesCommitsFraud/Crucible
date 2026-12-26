#!/usr/bin/env bash
# Makes a thin copy of a template and starts it. The copy only holds what differs, so the template must stay as it is: it has
# to be off, and it is not started again while there are copies.
#
#   clone.sh <template> [<name>]
#
# Without a name the copy gets a random one from names.txt that is still free. From the environment: MEMORY in MB (8192),
# CPUS (8), GUEST_USER (the name of the template).
# Nothing here may end a pipe early: with pipefail the writer's broken pipe would end the script.
set -euo pipefail
export LIBVIRT_DEFAULT_URI=qemu:///system
here="$(cd "$(dirname "$0")" && pwd)"
fail() { echo "error: $*" >&2; exit 1; }
template="${1:-}" name="${2:-}" user="${GUEST_USER:-${1:-}}"
[ -n "$template" ] || fail "clone.sh <template> [<name>]"
[ "$(virsh domstate "$template" 2>/dev/null)" = "shut off" ] || fail "$template has to be there and off"

exec 9>"/tmp/clone-$template-$(id -u).lock"; flock 9
taken="$(virsh list --all --name)"
if [ -z "$name" ]; then
    name="$(shuf "$here/names.txt" | grep -vxF "$taken" | sed -n 1p || true)"
    if [ -z "$name" ]; then
        first="$(shuf -n 1 "$here/names.txt")"; number=2
        while grep -qxF "$first-$number" <<<"$taken"; do number=$((number + 1)); done
        name="$first-$number"
    fi
fi
[[ "$name" =~ ^[a-z][a-z0-9-]{0,14}$ ]] || fail "the name needs 1 to 15 small letters, digits and hyphens"
grep -qxF "$name" <<<"$taken" && fail "there is a virtual machine $name already"

base="$(virsh domblklist "$template" --details | awk '$2 == "disk" && !n++ {print $4}')"
size="$(virsh vol-info --bytes "$base" | awk '/Capacity/ {print $2}')"
virsh vol-create-as "$template" "$name.qcow2" "$size" --format qcow2 --backing-vol "$base" --backing-vol-format qcow2 >/dev/null
disk="$(virsh vol-path --pool "$template" "$name.qcow2")"
xml="$(mktemp)"; trap 'rm -f "$xml"' EXIT
undo() {
    virsh destroy "$name" >/dev/null 2>&1 || true
    virsh undefine "$name" --nvram --tpm >/dev/null 2>&1 || true
    virsh vol-delete --pool "$template" "$name.qcow2" >/dev/null 2>&1 || true
}
trap 'undo; rm -f "$xml"' ERR
virsh dumpxml --inactive "$template" | python3 -c '
import sys, xml.etree.ElementTree as tree
name, disk, memory, cpus, template = sys.argv[1:]
root = tree.fromstring(sys.stdin.read()); devices = root.find("devices"); system = root.find("os")
root.find("name").text = name
for gone in ("uuid", "title", "description"):
    if root.find(gone) is not None: root.remove(root.find(gone))
note = tree.Element("description"); note.text = "Copy of " + template; root.insert(1, note)
if system.find("nvram") is not None: system.remove(system.find("nvram"))
for size in ("memory", "currentMemory"):
    root.find(size).text = memory; root.find(size).set("unit", "MiB")
root.find("vcpu").text = cpus
topology = root.find("cpu/topology")
if topology is not None: topology.set("cores", str(int(cpus) // 2)); topology.set("threads", "2")
for card in devices.findall("interface"): card.remove(card.find("mac"))
for it in devices.findall("disk"):
    if it.get("device") != "disk": devices.remove(it); continue
    for old in it.findall("backingStore"): it.remove(old)
    source = it.find("source"); source.attrib.clear(); it.set("type", "file"); source.set("file", disk)
print(tree.tostring(root, encoding="unicode"))' "$name" "$disk" "${MEMORY:-8192}" "${CPUS:-8}" "$template" >"$xml"
virsh define "$xml" >/dev/null
flock -u 9
virsh start "$name" >/dev/null

# A name and a key of its own. The key of the template is known to be on every copy, so it is not checked once.
address() { virsh domifaddr "$name" 2>/dev/null | awk '/ipv4/ {sub("/.*", "", $4); if (!n++) print $4}'; }
inside() { ssh -n -o BatchMode=yes -o ConnectTimeout=4 -o LogLevel=ERROR -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null "$user@$(address)" "$@"; }
await() { for _ in $(seq 60); do [ -n "$(address)" ] && inside "$1" 2>/dev/null | grep -qi "$2" && return; sleep 1; done; return 1; }
await hostname . || fail "$name does not answer, look at its screen"
inside "Remove-Item \$env:ProgramData\\ssh\\ssh_host_*; Rename-Computer -NewName ${name^^} -Force -WarningAction SilentlyContinue; shutdown /r /t 0" || true
sleep 5
await hostname "^$name" || fail "$name did not come back with its name"
trap 'rm -f "$xml"' ERR
echo "$name $(address)"
