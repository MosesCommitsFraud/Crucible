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
# The disks that templates had before their updates go once no virtual machine needs them any more.
replaced="$HOME/.local/share/crucible/replaced-disks"
sweep() {
  [ -s "$replaced" ] || return 0
  used=$(v list --all --name | sed '/^$/d' | while IFS= read -r it; do disks "$it"; done) || return 0
  cp "$replaced" "$replaced.old" && while IFS= read -r old; do
    if pool=$(v vol-pool "$old" 2>/dev/null); then
      pool=$(printf '%s\n' "$pool" | sed '/^$/d')
      on=$(v vol-list "$pool" | awk 'NR > 2 && NF {sub(/^ */, ""); sub(/  +.*/, ""); print}' | while IFS= read -r it; do
        v vol-dumpxml --pool "$pool" "$it" 2>/dev/null | sed -n '/<backingStore>/,$s|.*<path>\(.*\)</path>.*|\1|p'; done)
      printf '%s\n%s\n' "$used" "$on" | grep -qxF -- "$old" && { printf '%s\n' "$old"; continue; }
      v vol-delete "$old" >/dev/null 2>&1 || printf '%s\n' "$old"
    fi
  done <"$replaced.old" >"$replaced"
  rm -f "$replaced.old"
}
# Gives the template a new disk that holds what its updated copy has, and deletes the copy.
adopt() {
  mine
  is_off "$name" || fail 64 "$name has to be off"
  is_off "$template" || fail 62 "$template has to be there and off"
  from=$(disks "$name"); base=$(disks "$template")
  [ -n "$from" ] && [ -n "$base" ] && [ "$(printf '%s\n%s\n' "$from" "$base" | wc -l)" -eq 2 ] || fail 1 "$template needs exactly one disk"
  pool=$(v vol-pool "$from" | sed '/^$/d'); new="$template-$(date +%s).qcow2"
  need=$(printf '%s\n%s\n' "$from" "$base" | while IFS= read -r it; do v vol-info --bytes "$it"; done | awk '/^Allocation:/{all += $2} END{printf "%.0f", all}')
  room=$(v pool-info --bytes "$pool" | awk '/^Available:/{print $2}')
  [ "$room" -gt "$need" ] || fail 66 "the disk has no room for a new version of $template"
  size=$(v vol-info --bytes "$from" | awk '/^Capacity:/{print $2}')
  xml=$(mktemp) || exit 1
  printf '<volume><name>%s</name><capacity>%s</capacity><target><format type="qcow2"/></target></volume>' "$new" "$size" >"$xml"
  drop() { rm -f "$xml"; v vol-delete --pool "$pool" "$new" >/dev/null 2>&1; }
  trap 'drop; exit 1' HUP INT TERM
  v vol-create-from "$pool" "$xml" "$from" >/dev/null || { drop; exit 1; }
  # Making it took a while. Nobody may change the template between here and the end.
  alone
  { is_off "$template" && [ "$(disks "$template")" = "$base" ]; } || { drop; fail 62 "$template was changed meanwhile"; }
  disk=$(v vol-path --pool "$pool" "$new" | sed '/^$/d')
  v dumpxml --inactive "$template" | python3 -c '
import sys, xml.etree.ElementTree as tree
root = tree.fromstring(sys.stdin.buffer.read())
for it in root.find("devices").findall("disk"):
    if it.get("device", "disk") != "disk": continue
    for old in it.findall("backingStore"): it.remove(old)
    source = it.find("source"); source.attrib.clear(); it.set("type", "file"); source.set("file", sys.argv[1])
    it.find("driver").set("type", "qcow2")
sys.stdout.buffer.write(tree.tostring(root))' "$disk" >"$xml" && v define "$xml" >/dev/null || { drop; exit 1; }
  rm -f "$xml"; trap - HUP INT TERM
  mkdir -p "${replaced%/*}" && printf '%s\n' "$base" >>"$replaced"
  (remove) || exit 1
  rm -f "$beat"
}
# An update works in a copy of its own. It is one that nobody goes on with once it has not said anything for long.
beat="$HOME/.cache/crucible-renewal-$template"
beat() { touch "$beat"; }
renewal() {
  alone
  [ -z "$(find "$beat" -mmin -45 2>/dev/null)" ] || fail 67 "$template is being updated already"
  beat && (remove) || exit 1
  exec 9>&-; (make) || { code=$?; rm -f "$beat"; exit $code; }
}
abandon() { alone; (remove) || exit 1; rm -f "$beat"; }
until_off() {
  i=0
  until is_off "$name"; do [ $i -lt 360 ] || fail 1 "$name does not shut down"; sleep 5; i=$((i + 1)); done
}
# Whether nobody needs the machine: no virtual machine runs, no daemon, and nobody has been signed in from afar for a while.
idle() {
  [ -z "$(v list --name | sed '/^$/d')" ] && ! pgrep -x crucibled >/dev/null || fail 68 "it is in use"
  ps -eo etimes=,args= | awk '$1 > 90 && $2 ~ /^sshd(-session)?:$/ && $3 ~ /@/ {found = 1} END{exit !found}' && fail 68 "somebody is signed in"
  return 0
}
delete() { alone; remove; }
remove() {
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
  sweep
}
