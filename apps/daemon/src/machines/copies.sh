set -f
fail() { echo "$2" >&2; exit "$1"; }
alone() { mkdir -p "$HOME/.cache" && exec 9>"$HOME/.cache/crucible-copies.lock" && flock 9 || fail 1 "no lock for the copies"; }
is_off() { [ "$(v domstate "$1" 2>/dev/null)" = "shut off" ]; }
mine() { case "$(v desc "$name" 2>/dev/null)" in "Copy of "*) ;; *) fail 65 "$name was not made from a template";; esac; }
disks() { v domblklist "$1" --inactive --details | awk '$2 == "disk" {sub(/^ *[^ ]+ +[^ ]+ +[^ ]+ +/, ""); print}'; }
fits() {
  total=$(awk '/^MemTotal:/{printf "%d", $2 / 1024}' /proc/meminfo)
  left=$(awk '/^MemAvailable:/{printf "%d", $2 / 1024}' /proc/meminfo)
  given=$(v domstats --list-running --balloon | awk -F= '/balloon.current=/{all += $2} END{printf "%d", all / 1024}')
  [ $((total - given)) -ge "$left" ] || left=$((total - given))
  left=$((left - keeps)); [ "$left" -ge 0 ] || left=0
  [ "$left" -ge "$1" ] || fail 61 "$1 MB are needed and $left MB are free"
}
shape() {
  command -v python3 >/dev/null 2>&1 || fail 1 "python3 is missing on the machine"
  v dumpxml --inactive "$1" | python3 -c '
import sys, xml.etree.ElementTree as tree
name, disk, memory, cpus, template = sys.argv[1:]
root = tree.fromstring(sys.stdin.buffer.read()); devices = root.find("devices"); system = root.find("os")
for size in ("memory", "currentMemory"):
    if root.find(size) is not None: root.find(size).text = memory; root.find(size).set("unit", "MiB")
count = root.find("vcpu"); count.text = cpus; count.attrib.pop("current", None)
if root.find("vcpus") is not None: root.remove(root.find("vcpus"))
topology = root.find("cpu/topology")
if topology is not None:
    threads = 1 if int(cpus) % 2 else 2
    topology.attrib.clear()
    for key, value in (("sockets", 1), ("cores", int(cpus) // threads), ("threads", threads)): topology.set(key, str(value))
if disk:
    root.find("name").text = name
    for gone in ("uuid", "title", "description"):
        if root.find(gone) is not None: root.remove(root.find(gone))
    note = tree.Element("description"); note.text = "Copy of " + template; root.insert(1, note)
    if system.find("nvram") is not None: system.remove(system.find("nvram"))
    for card in devices.findall("interface"):
        if card.find("mac") is not None: card.remove(card.find("mac"))
    for it in devices.findall("disk"):
        if it.get("device", "disk") != "disk": devices.remove(it); continue
        for old in it.findall("backingStore"): it.remove(old)
        source = it.find("source"); source.attrib.clear(); it.set("type", "file"); source.set("file", disk)
        it.find("driver").set("type", "qcow2")
sys.stdout.buffer.write(tree.tostring(root))' "$name" "$2" "$memory" "$cpus" "$template"
}
undo() {
  v destroy "$name" >/dev/null 2>&1
  v undefine "$name" --nvram --tpm >/dev/null 2>&1
  v vol-delete --pool "$pool" "$name.qcow2" >/dev/null 2>&1
}
make() {
  alone
  is_off "$template" || fail 62 "$template has to be there and off"
  v dominfo "$name" >/dev/null 2>&1 && fail 63 "there is a virtual machine $name already"
  fits "$memory"
  base=$(disks "$template")
  [ -n "$base" ] && [ "$(printf '%s\n' "$base" | wc -l)" -eq 1 ] || fail 1 "$template needs exactly one disk"
  pool=$(v vol-pool "$base") || exit 1
  pool=$(printf '%s\n' "$pool" | sed '/^$/d')
  kind=$(v vol-dumpxml "$base" | awk -F"'" '/<format type=/ && !n++ {print $2}')
  size=$(v vol-info --bytes "$base" | awk '/^Capacity:/{print $2}')
  v vol-create-as "$pool" "$name.qcow2" "$size" --format qcow2 --backing-vol "$base" --backing-vol-format "${kind:-qcow2}" >/dev/null || exit 1
  trap undo HUP INT TERM
  disk=$(v vol-path --pool "$pool" "$name.qcow2" | sed '/^$/d')
  xml=$(mktemp) || { undo; exit 1; }
  shape "$template" "$disk" >"$xml" && v define "$xml" >/dev/null && v start "$name" >/dev/null; code=$?
  rm -f "$xml"
  [ $code -eq 0 ] || { undo; exit 1; }
}
start() { alone; fits "$memory"; v start "$name"; }
resize() {
  alone; mine
  is_off "$name" || fail 64 "$name has to be off"
  xml=$(mktemp) || exit 1
  shape "$name" "" >"$xml" && v define "$xml" >/dev/null; code=$?
  rm -f "$xml"
  [ $code -eq 0 ] || exit 1
}
delete() {
  alone
  all=$(v list --all --name) || exit 1
  printf '%s\n' "$all" | grep -qxF -- "$name" || exit 0
  mine
  all=$(disks "$name")
  v destroy "$name" >/dev/null 2>&1
  v undefine "$name" --nvram --tpm --snapshots-metadata >/dev/null || exit 1
  printf '%s\n' "$all" | while IFS= read -r disk; do
    [ -n "$disk" ] || continue
    # Only what is made on top of another disk. The one of a template never is.
    case "$(v vol-dumpxml "$disk" 2>/dev/null)" in *"<backingStore>"*) v vol-delete "$disk" >/dev/null;; esac
  done
}
