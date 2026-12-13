let
  desktop = builtins.getFlake (toString ../../..);
  hosts = builtins.getFlake "github:matthis-k/phenix-hosts/c8510f80dfe21e130896d0006f23c541cf935e19";
  bootProfile = import (hosts.outPath + "/modules/nixos/boot/common.nix");
  pkgs = desktop.inputs.nixpkgs.legacyPackages.x86_64-linux;
in
pkgs.testers.runNixOSTest {
  name = "phenix-boot-auth-review";
  enableOCR = true;
  node.pkgsReadOnly = false;

  nodes.machine = { lib, pkgs, ... }: {
    imports = [
      desktop.nixosModules.hyprland
      desktop.nixosModules.stylix
      hosts.nixosModules.locale
      bootProfile
    ];

    system.stateVersion = "26.05";
    virtualisation = {
      useBootLoader = true;
      useEFIBoot = true;
      cores = 2;
      memorySize = 4096;
      qemu.options = [
        "-vga none -device virtio-vga"
        "-rtc base=2026-12-13T15:40:00"
      ];
    };

    boot = {
      # Use the host policy instead of the NixOS test default verbosity.
      consoleLogLevel = lib.mkForce bootProfile.boot.consoleLogLevel;
      # The test driver needs a serial console. Do not let it force the
      # Plymouth renderer into text mode on the independent graphical output.
      kernelParams = [ "plymouth.ignore-serial-consoles" ];
      loader = {
        timeout = 8;
        grub = {
          enable = true;
          efiSupport = true;
          efiInstallAsRemovable = true;
          device = "nodev";
          gfxmodeEfi = "1920x1080,auto";
        };
      };

      initrd = {
        # Use the VM's display device instead of a physical host's GPU driver.
        kernelModules = [ "virtio_gpu" ];
        # A short pause in this review image makes the otherwise transient splash
        # observable. It doesn't alter the production boot module.
        systemd = {
          storePaths = [
            (lib.getExe' pkgs.coreutils "sleep")
            (lib.getExe' pkgs.coreutils "touch")
          ];
          services.phenix-review-observation = {
            wantedBy = [ "initrd.target" ];
            after = [ "plymouth-start.service" ];
            before = [ "initrd-switch-root.target" ];
            serviceConfig = {
              Type = "oneshot";
              # The initrd journal can be discarded on switch-root. Persist
              # proof that the daemon answered in this boot's own /run.
              ExecStart = [
                "/bin/plymouth --ping"
                "${lib.getExe' pkgs.coreutils "touch"} /run/phenix-plymouth-answered"
                "${lib.getExe' pkgs.coreutils "sleep"} 5"
              ];
            };
          };
        };
      };
    };

    phenix.de.hyprland = {
      enable = true;
      monitors = [
        {
          output = "";
          mode = "1920x1080@60";
        }
      ];
    };

    services.displayManager = {
      phenix.enable = true;
      autoLogin = {
        enable = true;
        user = "demo";
      };
    };
    # Exercise the real logind sleep transition without depending on firmware S3.
    systemd.sleep.settings.Sleep.SuspendState = "freeze";
    programs.phenix-lock = {
      enable = true;
      background = "blurred";
    };
    users.users.demo = {
      uid = 1000;
      description = "Demo Reviewer";
      isNormalUser = true;
      password = "phenixvmz";
    };

    environment.systemPackages = [ pkgs.jq ];
  };

  testScript = ''
    import os
    import re
    import subprocess
    import tempfile
    import time

    machine.start()
    # Begin sampling at power-on. Waiting for OCR before the first capture can
    # miss the boot menu entirely on a fast framebuffer transition.
    frames = 0
    for i in range(70):
        time.sleep(0.45)
        try:
            machine.screenshot(f"01-boot-{i:02d}")
        except Exception as error:
            print(f"Boot frame {i} not available: {error}")
        else:
            frames += 1
    assert frames >= 3, "too few boot frames to review"

    user = "runuser -u demo -- env XDG_RUNTIME_DIR=/run/user/1000 DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus"
    def wait_for_desktop():
        machine.wait_until_succeeds(
            f"{user} hyprctl -j -i 0 devices | jq -e 'any(.keyboards[]; (.active_keymap | ascii_downcase | startswith(\"german\")))'",
            timeout=120,
        )
        machine.wait_until_succeeds(f"{user} systemctl --user is-active hypridle.service", timeout=45)
        machine.wait_until_succeeds(f"{user} systemctl --user is-active hyprpolkitagent.service", timeout=45)
        machine.wait_until_succeeds("systemd-inhibit --list --no-pager | grep -i hypridle", timeout=45)
        session = machine.succeed("loginctl show-user demo --property=Display --value").strip()
        assert session, "No logind display session for the test user"
        return session

    # Full-frame OCR on a busy runner can take minutes per attempt. Bound
    # each probe and test related labels against the same framebuffer.
    def wait_for_labels(name, patterns, timeout):
        deadline = time.monotonic() + timeout
        last_text = ""
        with tempfile.TemporaryDirectory() as directory:
            image = os.path.join(directory, "frame.png")
            panel = os.path.join(directory, "panel.pgm")
            env = {**os.environ, "OMP_THREAD_LIMIT": "1", "MAGICK_THREAD_LIMIT": "1"}
            while time.monotonic() < deadline:
                machine.screenshot(image)
                try:
                    # The greeter and locker put their prompts in a right-hand
                    # panel up to 440 px wide. Full-screen OCR misses the small
                    # placeholder next to the blinking insertion cursor.
                    subprocess.run(
                        ["magick", image, "-gravity", "East", "-crop", "440x+0+0",
                         "+repage", "-colorspace", "gray", "-negate", "-resize", "200%", panel],
                        env=env,
                        check=True,
                        timeout=max(0.1, min(5, deadline - time.monotonic())),
                    )
                    result = subprocess.run(
                        ["tesseract", panel, "stdout", "--psm", "11"],
                        env=env,
                        check=True,
                        capture_output=True,
                        text=True,
                        timeout=max(0.1, min(10, deadline - time.monotonic())),
                    )
                except subprocess.TimeoutExpired:
                    continue
                last_text = result.stdout
                if all(re.search(pattern, last_text, re.IGNORECASE) for pattern in patterns):
                    return
                time.sleep(1)
        machine.screenshot(f"diagnostic-{name}")
        raise AssertionError(f"{name}: missing {patterns!r}; OCR read {last_text!r}")

    clock_labels = (r"\b16:[0-5][0-9]\b", r"Sunday,?\s+13\.?\s+December\s+2026")

    def type_password():
        machine.send_chars("phenixvm")
        # A physical Y key must produce Z on the German keyboard.
        machine.send_key("y")
        machine.send_key("ret")

    # Verify a real Hyprland session before delivering any keyboard input.
    initial = wait_for_desktop()
    machine.screenshot("02-initial-hyprland")
    print("Boot command line:", machine.succeed("cat /proc/cmdline").strip())
    print("Active consoles:", machine.succeed("cat /sys/class/tty/console/active").strip())
    print(machine.succeed("journalctl -b -u plymouth-start.service -u plymouth-quit.service --no-pager"))
    machine.succeed("test -f /run/phenix-plymouth-answered")
    machine.succeed("systemctl show plymouth-quit.service -p Result --value | grep -Fx success")
    machine.succeed(f"{user} uwsm stop")
    wait_for_labels("greeter", (r"\bSign\s*in\b", *clock_labels), timeout=150)
    machine.screenshot("03-boot-greeter")
    machine.wait_until_fails(f"loginctl show-session {initial}", timeout=45)
    machine.fail("pgrep -u demo -x Hyprland")

    machine.send_key("alt-u")
    machine.sleep(1)
    machine.send_chars("demo")
    machine.send_key("ret")
    wait_for_labels("greeter-password", ("Password",), timeout=75)
    type_password()

    session = wait_for_desktop()
    assert session != initial, "Login reused the logged-out session"
    machine.screenshot("04-hyprland")

    def check_locked():
        machine.wait_until_succeeds(f"test $(loginctl show-session {session} --property=LockedHint --value) = yes", timeout=30)
        wait_for_labels("lock", (r"\bSession\s+locked\b", *clock_labels), timeout=75)

    def unlock():
        type_password()
        machine.wait_until_succeeds(f"test $(loginctl show-session {session} --property=LockedHint --value) = no", timeout=45)
        machine.wait_until_succeeds("test ! -e /run/user/1000/phenix-lock/background.png", timeout=45)
        assert machine.succeed("loginctl show-user demo --property=Display --value").strip() == session

    machine.succeed(f"{user} loginctl lock-session {session}")
    check_locked()
    # A busy software renderer can miss the capture deadline. Require a private
    # derivative or a confirmed wallpaper load, never a blank lock surface.
    try:
        machine.wait_until_succeeds(
            "if test -e /run/user/1000/phenix-lock/background.png; then "
            "test \"$(stat -c %u:%a /run/user/1000/phenix-lock/background.png)\" = 1000:600 "
            "&& test -s /run/user/1000/phenix-lock/background.png; else "
            "journalctl -b _SYSTEMD_USER_UNIT=phenix-lock.service --no-pager -o cat "
            "| grep -F 'Phenix lock loaded the fallback wallpaper'; fi",
            timeout=30,
        )
    except Exception:
        machine.screenshot("05-hyprland-lock-missing-blur")
        print(machine.succeed(f"{user} journalctl --user -b -u phenix-lock.service -n 50 --no-pager"))
        raise
    machine.screenshot("05-hyprland-lock")
    unlock()
    machine.screenshot("06-hyprland-unlocked")

    # Enter sleep from an unlocked desktop. Let hypridle request the lock,
    # then check the kernel transition and prompt before sending any input.
    machine.wait_until_succeeds("systemd-inhibit --list --no-pager | grep -i hypridle", timeout=30)
    machine.succeed("echo +15 > /sys/class/rtc/rtc0/wakealarm && systemctl suspend", timeout=45)
    time.sleep(17)
    machine.succeed("journalctl -b -k -o cat | grep -F 'PM: suspend exit'", timeout=40)
    check_locked()
    machine.screenshot("07-resume-locked")
    unlock()
    machine.screenshot("08-resume-unlocked")
  '';
}
