#!/usr/bin/env python3
"""Boot the actual ISO with a disposable internal disk, then exercise the live GUI.

Requires QEMU, OVMF, sgdisk and a Linux host. No host block devices are attached.
Screenshots and guest journal are retained even on failure.
"""
import base64
import json
import os
import pathlib
import shutil
import socket
import subprocess
import sys
import time

ISO = pathlib.Path(sys.argv[1]).resolve()
OUT = pathlib.Path(sys.argv[2] if len(sys.argv) > 2 else "vm-results").resolve()
OUT.mkdir(parents=True, exist_ok=True)
QMP = OUT / "qmp.sock"
QGA = OUT / "qga.sock"
FULL_INSTALL = "--install" in sys.argv[3:]
USER_PASSWORD = "VmTest38passphrase" if FULL_INSTALL else "VmTest-38-passphrase"
DISK_PASSWORD = "VmDisk38passphrase"


def wait_for(fn, timeout=180, description="condition"):
    end = time.monotonic() + timeout
    last = None
    while time.monotonic() < end:
        try:
            result = fn()
            if result:
                return result
        except (OSError, RuntimeError, ValueError, IndexError) as err:
            last = err
        time.sleep(2)
    raise RuntimeError(f"Timed out waiting for {description}: {last}")


class RPC:
    def __init__(self, path, qmp=False):
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.settimeout(20)
        self.sock.connect(str(path))
        self.stream = self.sock.makefile("rwb")
        if qmp:
            self.read()
            self.call("qmp_capabilities")

    def close(self):
        self.stream.close()
        self.sock.close()

    def read(self):
        line = self.stream.readline()
        if not line:
            raise RuntimeError("RPC connection closed")
        return json.loads(line)

    def call(self, cmd, args=None):
        self.stream.write(json.dumps({"execute": cmd, "arguments": args or {}}).encode() + b"\n")
        self.stream.flush()
        while True:
            result = self.read()
            if "error" in result:
                raise RuntimeError(f"{cmd}: {result['error']}")
            if "return" in result:
                return result["return"]


def guest(command, timeout=60, check=True, stdout_only=False):
    pid = agent.call("guest-exec", {
        "path": "/run/current-system/sw/bin/bash",
        "arg": ["-c", "export PATH=/run/wrappers/bin:/run/current-system/sw/bin:$PATH\n" + command],
        "capture-output": True,
    })["pid"]
    result = wait_for(lambda: (r if (r := agent.call("guest-exec-status", {"pid": pid})).get("exited") else None),
                      timeout, command[:80])
    stdout = base64.b64decode(result.get("out-data", "")).decode(errors="replace")
    stderr = base64.b64decode(result.get("err-data", "")).decode(errors="replace")
    if check and result.get("exitcode") != 0:
        raise RuntimeError(f"{command}\n{stdout}\n{stderr}\n{result}")
    if stdout_only:
        return stdout
    return stdout + stderr


def user(command, check=True, stdout_only=False):
    return guest("runuser -u nixos -- env XDG_RUNTIME_DIR=/run/user/1000 "
                 "DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus "
                 "bash -c " + shell_quote("export PATH=/etc/profiles/per-user/nixos/bin:/run/wrappers/bin:/run/current-system/sw/bin:$PATH\n" + "eval \"$(systemctl --user show-environment | grep -E '^(WAYLAND_DISPLAY|DISPLAY|XAUTHORITY|HYPRLAND_INSTANCE_SIGNATURE)=' | sed 's/^/export /')\"\n" + command), check=check, stdout_only=stdout_only)


def shell_quote(s):
    import shlex
    return shlex.quote(s)


def screenshot(name):
    monitor.call("screendump", {"filename": str(OUT / (name + ".ppm"))})


def xdo(command):
    return user('eval "$(systemctl --user show-environment | grep -E "^(DISPLAY|XAUTHORITY)=" | sed "s/^/export /")"; xdotool ' + command)


def installer_window():
    return xdo("search --onlyvisible --class calamares").strip().splitlines()[-1]


disk = OUT / "target.img"
with disk.open("wb") as fd:
    fd.truncate((477 if FULL_INSTALL else 64) * 1024**3)
# Only a sparse disposable VM image is passed to sgdisk. The install variant
# supplies the EFI partition as a fixture; Calamares must create the root.
if FULL_INSTALL:
    subprocess.run(["sgdisk", "-o", "-n", "1:2048:+2G", "-t", "1:ef00", str(disk)], check=True)
else:
    # Simulate the fully allocated OEM Windows disk for the detection smoke.
    subprocess.run(["sgdisk", "-o", "-n", "1:2048:+128M", "-t", "1:0c01",
                    "-n", "2:0:+200M", "-t", "2:ef00",
                    "-n", "3:0:-990M", "-t", "3:0700",
                    "-n", "4:0:0", "-t", "4:2700", str(disk)], check=True)
ovmf = pathlib.Path(os.environ.get("OVMF_DIR", "/usr/share/OVMF"))
vars_file = OUT / "OVMF_VARS.fd"
shutil.copyfile(ovmf / "OVMF_VARS_4M.fd", vars_file)
for path in (QMP, QGA):
    path.unlink(missing_ok=True)
log = (OUT / "qemu.log").open("w")
vm_command = [
    "qemu-system-x86_64", "-machine", "q35,accel=kvm:tcg",
    "-cpu", "max", "-smp", "4", "-m", "6144", "-display", "none",
    "-vga", "virtio", "-netdev", "user,id=net", "-device", "virtio-net-pci,netdev=net",
    "-drive", f"if=pflash,format=raw,readonly=on,file={ovmf / 'OVMF_CODE_4M.fd'}",
    "-drive", f"if=pflash,format=raw,file={vars_file}",
    "-drive", f"if=virtio,format=raw,file={disk}",
    "-cdrom", str(ISO), "-boot", "order=d",
    "-qmp", f"unix:{QMP},server=on,wait=off",
    "-chardev", f"socket,path={QGA},server=on,wait=off,id=ga",
    "-device", "virtio-serial", "-device", "virtserialport,chardev=ga,name=org.qemu.guest_agent.0",
    "-serial", f"file:{OUT / 'serial.log'}",
]
vm = subprocess.Popen(vm_command, stdout=log, stderr=subprocess.STDOUT)
agent = monitor = None
try:
    monitor = wait_for(lambda: RPC(QMP, qmp=True), 60, "QEMU monitor")
    def connect_agent():
        probe = RPC(QGA)
        try:
            probe.call("guest-sync", {"id": 12345})
            return probe
        except Exception:
            probe.close()
            raise
    agent = wait_for(connect_agent, 300, "booted live guest agent")
    wait_for(lambda: user("systemctl --user is-active phenix-shell.service").strip() == "active",
             180, "automatic graphical login and shell")
    if FULL_INSTALL:
        guest("test -b /dev/vda1 && test ! -b /dev/vda2 && mkfs.fat -F 32 /dev/vda1")
    print(guest("lsblk -o NAME,SIZE,TYPE,MOUNTPOINTS"), flush=True)
    screenshot("01-live-desktop")
    failures = []
    # Exercise the actual live launcher and require completed, nonempty results.
    def launcher_query(query, expected):
        user("phenix-shell ipc call launcher setQuery " + shell_quote(query))
        def ready():
            raw = user("phenix-shell ipc call launcher state visual", stdout_only=True)
            (OUT / ("launcher-" + expected + "-raw.log")).write_text(raw)
            # IPC may print a status prefix before the JSON payload.
            decoder = json.JSONDecoder()
            state = None
            for i, char in enumerate(raw):
                if char != "{":
                    continue
                try:
                    candidate, _ = decoder.raw_decode(raw[i:])
                except ValueError:
                    continue
                if isinstance(candidate, dict) and "query" in candidate:
                    state = candidate
                    break
            if state is None:
                raise ValueError(f"No launcher state JSON in stdout: {raw[:500]!r}")
            (OUT / ("launcher-" + expected + ".json")).write_text(json.dumps(state, indent=2))
            if state.get("query") != query or state.get("modelBusy") or not state.get("resultsCount"):
                return False
            if not any(expected.lower() in str(row.get("title", "")).lower() for row in state.get("rows", [])):
                return False
            return state
        wait_for(ready, 30, "launcher result for " + query)
    try:
        user("phenix-shell ipc call launcher open")
        for query, expected in (("4+6", "10"), ("Installer", "Installer")):
            try:
                launcher_query(query, expected)
                screenshot("launcher-" + expected)
            except RuntimeError as err:
                failures.append(str(err))
    except RuntimeError as err:
        failures.append(str(err))
    finally:
        user("phenix-shell ipc call launcher close", check=False)
    # Use the same entry point as the launcher, not a test-only root invocation.
    user("systemd-run --user --unit=phenix-installer-smoke phenix-installer -d")
    window = wait_for(installer_window, 90, "Calamares XWayland window")
    screenshot("02-installer-welcome")
    # Drive the actual Qt GUI. These snapshots require visual inspection to
    # confirm which page was reached; a running process alone is not a pass.
    xdo(f"windowactivate --sync {window}")
    # The personalized ISO now goes directly from Welcome to Users.
    # Capture the locked identity and exercise the password entry page.
    xdo("key alt+n")
    time.sleep(4)
    screenshot("03-users")
    installer_window()
    # Full name / login are read-only and the root password is disabled.
    # Tab reaches the first available password input from the page.
    xdo("key Tab")
    xdo("type --clearmodifiers " + shell_quote(USER_PASSWORD))
    xdo("key Tab")
    xdo("type --clearmodifiers " + shell_quote(USER_PASSWORD))
    time.sleep(4)
    screenshot("04-after-password-input")
    installer_window()
    xdo("key alt+n")
    time.sleep(4)
    screenshot("05-partition-page")
    installer_window()
    guest("! coredumpctl --no-pager list 2>/dev/null | grep -Ei 'calamares|quickshell'")
    if failures:
        raise RuntimeError("\n".join(failures))
    print("ISO boot, launcher results and GUI process survival checks passed; page screenshots require review.", flush=True)

    if FULL_INSTALL:
        # The production Qt wizard is driven using its labeled keyboard
        # shortcuts, and each dialog is captured before submission.
        def dialog(title):
            return wait_for(
                lambda: xdo("search --onlyvisible --name " + shell_quote(title)).strip(),
                15, title,
            )

        def keys(sequence):
            xdo("key --clearmodifiers " + sequence)
            time.sleep(0.5)

        def type_text(value):
            xdo("type --clearmodifiers " + shell_quote(value))
            time.sleep(0.5)

        def open_manual():
            keys("alt+n")
            time.sleep(3)
            screenshot("06-manual-partitions")

        open_manual()
        # EFI fixture is the first row; the initially disabled Revert button
        # is skipped in the Qt tab order.
        keys("alt+v Tab Home alt+e")
        dialog("Edit Existing Partition")
        keys("alt+m ctrl+a")
        type_text("/boot")
        keys("Tab")
        screenshot("07-efi-mount")
        keys("Return")
        time.sleep(2)

        # Select the trailing free-space row and create the Btrfs/LUKS root.
        # Revert is now enabled, hence two tabs from the device selector.
        keys("alt+v Tab Tab End alt+a")
        dialog("Create a Partition")
        keys("alt+z ctrl+a")
        type_text(str(275 * 1024))
        keys("alt+l b t r f s")
        # The encrypted partition editor changes tab order when encryption
        # is enabled. Explicitly focus the two passphrase fields and mount
        # point instead of tabbing into an editable mount-point combo box.
        # These coordinates are relative to the measured 1280x800 test display.
        geometry = xdo("getdisplaygeometry").strip().split()
        if geometry != ["1280", "800"]:
            raise RuntimeError(f"Unexpected installer test display geometry: {geometry}")
        keys("alt+c")
        for x, y, value in ((550, 294, DISK_PASSWORD),
                            (720, 294, DISK_PASSWORD),
                            (550, 339, "/")):
            xdo(f"mousemove {x} {y} click 1")
            keys("ctrl+a")
            type_text(value)
        screenshot("08-encrypted-root-dialog")
        xdo("mousemove 853 709 click 1")
        def partition_dialog_closed():
            return not user('xdotool search --onlyvisible --name "Create a Partition" 2>/dev/null || true').strip()
        wait_for(partition_dialog_closed, 15, "valid encrypted partition accepted")
        time.sleep(3)
        screenshot("09-planned-partitions")
        keys("alt+n")
        time.sleep(3)
        screenshot("10-install-summary")
        # In the standard full-screen wizard this is the Next/Install button.
        xdo("mousemove 1105 777 click 1")
        time.sleep(2)
        screenshot("11-install-confirmation")
        keys("alt+i")
        time.sleep(3)
        screenshot("12-install-start")

        # Fail fast on Calamares's real failure signal; never report success
        # merely because a window exists. Observe mounting and unmounting,
        # then inspect the installed disk independently.
        deadline = time.monotonic() + 100 * 60
        saw_mount = False
        start_deadline = time.monotonic() + 5 * 60
        while time.monotonic() < deadline:
            journal = guest(
                "journalctl -b --no-pager -o cat _SYSTEMD_USER_UNIT=phenix-installer-smoke.service",
                check=False,
            )
            (OUT / "installation.log").write_text(journal)
            if "Installation failed:" in journal:
                raise RuntimeError("Calamares reported installation failure; see installation.log")
            mounts = guest("lsblk -nr -o MOUNTPOINT /dev/vda1 /dev/vda2 2>/dev/null || true").strip()
            if mounts:
                saw_mount = True
            elif saw_mount:
                break
            elif time.monotonic() > start_deadline:
                raise RuntimeError("Calamares did not mount the target within five minutes; installation did not start")
            time.sleep(10)
        else:
            raise RuntimeError("Installation did not complete and unmount before deadline")
        time.sleep(5)
        screenshot("13-install-finished")
        table = json.loads(guest("sfdisk --json /dev/vda", stdout_only=True))["partitiontable"]
        (OUT / "partition-table.json").write_text(json.dumps(table, indent=2))
        parts = table["partitions"]
        sector = table.get("sectorsize", 512)
        capacity = int(guest("blockdev --getsize64 /dev/vda", stdout_only=True))
        assert table["label"] == "gpt" and len(parts) == 2, table
        assert parts[0]["type"].lower() == "c12a7328-f81f-11d2-ba4b-00a0c93ec93b", table
        assert abs(parts[0]["size"] * sector - 2 * 1024**3) <= 1024**2, table
        assert abs(parts[1]["size"] * sector - 275 * 1024**3) <= 1024**2, table
        free = capacity - (parts[1]["start"] + parts[1]["size"]) * sector
        assert 199 * 1024**3 < free < 201 * 1024**3, free

        password = shell_quote(DISK_PASSWORD)
        verification = guest(
            "set -eu\n"
            "cryptsetup luksDump /dev/vda2 | grep -Eq '^Version:[[:space:]]+2'\n"
            f"printf %s {password} | cryptsetup open --test-passphrase --key-file - /dev/vda2\n"
            f"printf %s {password} | cryptsetup open --readonly --key-file - /dev/vda2 vm-verify-root\n"
            "target=/mnt/phenix-verify\n"
            "mkdir -p \"$target\"\n"
            "trap 'umount \"$target/boot\" 2>/dev/null || true; umount \"$target\" 2>/dev/null || true; cryptsetup close vm-verify-root' EXIT\n"
            "mount -o ro /dev/mapper/vm-verify-root \"$target\"\n"
            "if ! test -d \"$target/etc/nixos\"; then umount \"$target\"; mount -o ro,subvol=@ /dev/mapper/vm-verify-root \"$target\"; fi\n"
            "test \"$(findmnt -no FSTYPE --target \"$target\")\" = btrfs\n"
            "mount -o ro /dev/vda1 \"$target/boot\"\n"
            "test -s \"$target/etc/nixos/flake.lock\"\n"
            "test -s \"$target/etc/nixos/phenix-source/flake.lock\"\n"
            "test -s \"$target/boot/grub/grub.cfg\"\n"
            "test -n \"$(find \"$target/boot/EFI\" -type f -iname '*.efi' -print -quit)\"\n"
            "test -z \"$(find \"$target/boot\" -type f -iname '*keyfile*' -print -quit)\"\n"
            "uuid=$(blkid -s UUID -o value /dev/vda2)\n"
            "grep -F \"$uuid\" \"$target/etc/nixos/\"*.nix\n"
            "profile=$(readlink \"$target/nix/var/nix/profiles/system\")\n"
            "case \"$profile\" in /nix/store/*) system=$profile;; *) system=$(readlink \"$target/nix/var/nix/profiles/$profile\");; esac\n"
            "test -e \"$target$system/init\"\n"
            "printf 'Verified LUKS2, Btrfs, GPT layout, locked target flake and GRUB: %s\\n' \"$system\"\n"
        )
        (OUT / "installed-disk.log").write_text(verification)
        print(verification, flush=True)

        # Shut the live VM down and boot the SAME installed disk without the
        # ISO. Observe the graphical unlock, then authenticate on a real tty.
        # The HTTP callback is a machine-checkable login proof, not a screen
        # heuristic. All passwords here belong only to the disposable fixture.
        guest("sync")
        guest("systemctl poweroff --no-block", check=False)
        try:
            vm.wait(timeout=60)
        except subprocess.TimeoutExpired:
            vm.terminate()
            vm.wait(timeout=20)
        agent.close()
        monitor.close()
        agent = monitor = None
        for path in (QMP, QGA):
            path.unlink(missing_ok=True)
        cold = vm_command.copy()
        idx = cold.index("-cdrom")
        del cold[idx:idx + 2]
        cold[cold.index("-boot") + 1] = "order=c"
        cold[cold.index("-serial") + 1] = f"file:{OUT / 'cold-serial.log'}"
        vm = subprocess.Popen(cold, stdout=log, stderr=subprocess.STDOUT)
        monitor = wait_for(lambda: RPC(QMP, qmp=True), 60, "cold-boot QMP")

        def send_key(*qcodes):
            monitor.call("send-key", {"keys": [{"type": "qcode", "data": k} for k in qcodes], "hold-time": 70})
            time.sleep(0.14)

        def type_keys(value, german=True):
            for char in value:
                if char.isascii() and char.isalnum():
                    send_key(*(["shift", char.lower()] if char.isupper() else [char]))
                elif char == " ":
                    send_key("spc")
                elif char == ".":
                    send_key("dot")
                elif char == ":":
                    send_key("shift", "dot" if german else "semicolon")
                else:
                    raise ValueError(f"Unsupported fixture character {char!r}")

        time.sleep(30)
        screenshot("14-cold-boot-unlock")
        type_keys(DISK_PASSWORD)
        send_key("ret")
        time.sleep(70)
        screenshot("15-installed-desktop")
        send_key("ctrl", "alt", "f2")
        time.sleep(5)
        type_keys("matthisk")
        send_key("ret")
        time.sleep(2)
        type_keys(USER_PASSWORD)
        send_key("ret")
        time.sleep(5)
        screenshot("16-installed-login")
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            listener.listen(1)
            listener.settimeout(45)
            port = listener.getsockname()[1]
            type_keys(f"curl 10.0.2.2:{port}")
            send_key("ret")
            conn, _ = listener.accept()
            with conn:
                conn.settimeout(5)
                request = conn.recv(4096)
                if not request.startswith(b"GET / HTTP/"):
                    raise RuntimeError(f"Unexpected installed-guest callback {request!r}")
                conn.sendall(b"HTTP/1.1 200 OK\r\nContent-Length: 7\r\nConnection: close\r\n\r\nboot-ok")
            (OUT / "cold-boot.log").write_text("Installed disk booted, fixture account authenticated, guest HTTP callback received.\n")
        screenshot("17-installed-terminal")
        print("Encrypted installation, disk inspection and cold-boot login checks passed.", flush=True)
finally:
    if agent:
        try:
            (OUT / "guest-journal.log").write_text(guest("journalctl -b --no-pager -n 2500", check=False))
        except Exception as err:
            print(f"Journal unavailable: {err}", file=sys.stderr)
    if monitor:
        try:
            screenshot("99-final")
        except Exception:
            pass
    vm.terminate()
    try:
        vm.wait(timeout=20)
    except subprocess.TimeoutExpired:
        vm.kill()
        vm.wait()
    log.close()
    disk.unlink(missing_ok=True)
    vars_file.unlink(missing_ok=True)
