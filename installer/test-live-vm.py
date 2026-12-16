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
    fd.truncate(64 * 1024**3)
# Simulate a fully allocated OEM Windows disk; no real Windows data or host disk.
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
vm = subprocess.Popen([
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
], stdout=log, stderr=subprocess.STDOUT)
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
    xdo("type --clearmodifiers 'VmTest-38-passphrase'")
    xdo("key Tab")
    xdo("type --clearmodifiers 'VmTest-38-passphrase'")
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
