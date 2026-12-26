#!/usr/bin/env bash
# Installs Windows 11 without questions into a new virtual machine that becomes a template. Runs on the machine with libvirt,
# as a user of the group "libvirt". Needs virt-install, xorriso, swtpm and OVMF.
#
#   create.sh <name> <windows.iso> <virtio-win.iso> <public keys>
#
# From the environment: LANGUAGE_TAG (de-DE), KEYBOARD (0407:00000407), GUEST_USER (the name in small letters),
# MEMORY in MB (16384), CPUS (12), DISK in GB (200), FOLDER for the disk (/var/lib/libvirt/images/<name>).
set -euo pipefail
export LIBVIRT_DEFAULT_URI=qemu:///system
here="$(cd "$(dirname "$0")" && pwd)"
fail() { echo "error: $*" >&2; exit 1; }
[ $# = 4 ] || fail "create.sh <name> <windows.iso> <virtio-win.iso> <public keys>"
name="$1" windows="$(realpath "$2")" virtio="$(realpath "$3")" keys="$4"
[[ "$name" =~ ^[a-z][a-z0-9-]{0,14}$ ]] || fail "the name needs 1 to 15 small letters, digits and hyphens"
user="${GUEST_USER:-$name}" folder="${FOLDER:-/var/lib/libvirt/images/$name}"
[[ "$user" =~ ^[a-z][a-z0-9]{0,19}$ ]] || fail "GUEST_USER needs small letters and digits"
for file in "$windows" "$virtio" "$keys"; do [ -f "$file" ] || fail "$file is missing"; done
grep -qE '^(ssh|ecdsa|sk)-' "$keys" || fail "$keys has no public key"
virsh dominfo "$name" >/dev/null 2>&1 && fail "there is a virtual machine $name already"

# Windows takes a computer name that is also the name of the account for a conflict.
computer="${name^^}"; [ "${user^^}" = "$computer" ] && computer="${computer:0:12}-PC"

work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
sed -e "s/@NAME@/$computer/; s/@USER@/$user/; s/@LANGUAGE@/${LANGUAGE_TAG:-de-DE}/; s/@KEYBOARD@/${KEYBOARD:-0407:00000407}/" \
    "$here/autounattend.xml" >"$work/autounattend.xml"
cp "$here/first-logon.ps1" "$work/"
grep -E '^(ssh|ecdsa|sk)-' "$keys" >"$work/keys.pub"

if ! virsh pool-info "$name" >/dev/null 2>&1; then
    virsh pool-define-as "$name" dir --target "$folder" >/dev/null
    virsh pool-build "$name" >/dev/null
    virsh pool-start "$name" >/dev/null
    virsh pool-autostart "$name" >/dev/null
fi
xorriso -as mkisofs -quiet -J -joliet-long -r -V TEMPLATE -o "$work/answers.iso" "$work/autounattend.xml" \
    "$work/first-logon.ps1" "$work/keys.pub"
virsh vol-delete --pool "$name" answers.iso >/dev/null 2>&1 || true
virsh vol-create-as "$name" answers.iso "$(stat -c %s "$work/answers.iso")" --format raw >/dev/null
virsh vol-upload --pool "$name" answers.iso "$work/answers.iso"

cpus="${CPUS:-12}"
virt-install --name "$name" --os-variant win11 --memory "${MEMORY:-16384}" \
    --vcpus "$cpus,sockets=1,cores=$((cpus / 2)),threads=2" --cpu host-passthrough --machine q35 \
    --boot uefi,firmware.feature0.name=secure-boot,firmware.feature0.enabled=yes,firmware.feature1.name=enrolled-keys,firmware.feature1.enabled=yes \
    --tpm backend.type=emulator,backend.version=2.0,model=tpm-crb \
    --disk "pool=$name,size=${DISK:-200},format=qcow2,bus=virtio,driver.discard=unmap,driver.cache=none,driver.io=native,boot.order=1" \
    --disk "$windows,device=cdrom,bus=sata,boot.order=2" \
    --disk "$virtio,device=cdrom,bus=sata" \
    --disk "vol=$name/answers.iso,device=cdrom,bus=sata" \
    --network network=default,model=virtio --graphics vnc,listen=127.0.0.1 --video virtio \
    --channel unix,target.type=virtio,target.name=org.qemu.guest_agent.0 \
    --memballoon model=virtio,autodeflate=on,freePageReporting=on \
    --noautoconsole --wait 0

# "Press any key to boot from CD or DVD"
for _ in $(seq 12); do virsh send-key "$name" KEY_ENTER >/dev/null 2>&1 || true; sleep 1; done
echo "Windows installs itself now. It is ready when C:\\Template\\first-logon.done is there."
