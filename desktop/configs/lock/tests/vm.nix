{
  pkgs,
  quickshell,
  lockConfig,
  captureHelper,
  qmlImportPath,
  lockModule,
}:
pkgs.testers.runNixOSTest {
  name = "phenix-lock-screen";
  enableOCR = true;

  nodes.machine =
    { config, pkgs, ... }:
    let
      desktop = pkgs.writeShellScript "lock-vm-desktop" ''
        printf '\nPhenix desktop fixture\n'
        ${pkgs.coreutils}/bin/touch "$XDG_RUNTIME_DIR/lock-vm-desktop-ready"
        while IFS= read -r line; do
          if [[ "$line" == uncovered ]]; then
            ${pkgs.coreutils}/bin/touch "$HOME/uncovered"
          fi
        done
      '';
      keyboard = config.services.xserver.xkb;
      lock = pkgs.writeShellScript "lock-vm-locker" ''
        pidFile="$XDG_RUNTIME_DIR/lock-vm.pid"
        exec >> "$XDG_RUNTIME_DIR/lock-vm.log" 2>&1
        export QT_QPA_PLATFORM=wayland
        export QT_QUICK_BACKEND=software
        export QML_IMPORT_PATH="${qmlImportPath}"
        export QS_ICON_THEME=Adwaita
        export XDG_DATA_DIRS="${pkgs.adwaita-icon-theme}/share:/run/current-system/sw/share"
        export XKB_DEFAULT_LAYOUT=${pkgs.lib.escapeShellArg keyboard.layout}
        export PHENIX_LOCK_BACKGROUND="$(cat "$XDG_RUNTIME_DIR/lock-vm-mode" 2>/dev/null || echo blurred)"
        export PHENIX_LOCK_BLURRED_FILE="$XDG_RUNTIME_DIR/phenix-lock/background.png"
        export PHENIX_LOCK_CAPTURE_HELPER="${pkgs.lib.getExe captureHelper}"
        if [[ -e "$XDG_RUNTIME_DIR/lock-vm-capture-unavailable" ]]; then
          export PHENIX_LOCK_CAPTURE_HELPER="${pkgs.coreutils}/bin/false"
        fi
        export PHENIX_LOCK_BUSCTL="${pkgs.systemd}/bin/busctl"
        if [[ -s "$pidFile" ]] && kill -0 "$(<"$pidFile")" 2>/dev/null; then
          exec ${pkgs.lib.getExe quickshell} -p ${lockConfig}/lock ipc call phenixLock request
        fi
        printf '%s\n' "$$" > "$pidFile"
        exec ${config.systemd.user.services.phenix-lock.serviceConfig.ExecStart} --verbose
      '';
      swayConfig = pkgs.writeText "lock-vm-sway.conf" ''
        input type:keyboard xkb_layout ${keyboard.layout}
        output * bg ${./desktop-fixture.png} fill
        for_window [app_id="lock-vm-terminal"] floating enable, resize set width 600 px height 240 px, move position center
        exec ${pkgs.foot}/bin/foot --app-id=lock-vm-terminal --font=monospace:size=18 ${desktop}
        bindsym F8 exec ${lock}
      '';
      mprisPython = pkgs.python3.withPackages (ps: [ ps.dbus-next ]);
      swayWithMedia = pkgs.writeShellScript "lock-vm-sway-with-media" ''
        ${mprisPython}/bin/python3 ${../../phenix-shell/tests/mpris-fixture.py} > "$XDG_RUNTIME_DIR/lock-vm-mpris.log" 2>&1 &
        export WLR_RENDERER=pixman
        exec ${pkgs.sway}/bin/sway -c ${swayConfig}
      '';
      swaySession = pkgs.writeShellScript "lock-vm-session" ''
        exec ${pkgs.dbus}/bin/dbus-run-session -- ${swayWithMedia}
      '';
    in
    {
      imports = [ lockModule ];
      programs.phenix-lock.enable = true;
      fonts.packages = [ pkgs.dejavu_fonts ];
      virtualisation = {
        qemu.options = [
          "-vga none -device virtio-gpu-pci"
          "-rtc base=2026-12-13T15:40:00"
        ];
        memorySize = 2048;
      };
      time.timeZone = "Europe/Berlin";
      i18n = {
        defaultLocale = "en_US.UTF-8";
        extraLocaleSettings.LC_TIME = "de_DE.UTF-8";
      };

      users.users.demo = {
        uid = 1000;
        isNormalUser = true;
        password = "phenixvmz";
      };

      environment.systemPackages = [
        pkgs.sway
        (pkgs.writeShellScriptBin "lock-vm-request" "exec ${lock}")
      ];

      services = {
        # Replay explicitly requests the packaged locker from Sway.
        hypridle.enable = false;
        xserver.xkb.layout = "de";
        greetd = {
          enable = true;
          settings = {
            initial_session = {
              command = toString swaySession;
              user = "demo";
            };
            default_session.command = "${pkgs.greetd}/bin/agreety --cmd ${swaySession}";
          };
        };
      };
    };

  testScript = ''
    import os
    import subprocess

    machine.start()
    machine.wait_for_unit("greetd.service")
    machine.wait_for_file("/run/user/1000/lock-vm-desktop-ready", timeout=60)
    # Send the lock request through Sway so the test controls when the
    # compositor executes it and retains diagnostics if the surface fails.
    def request_lock():
        challenge_count = int(
            machine.succeed("grep -c 'responseRequired: 1' /run/user/1000/lock-vm.log 2>/dev/null || true").strip() or "0"
        )
        machine.succeed(
            "socket=$(find /run/user/1000 -name 'sway-ipc*.sock' -print -quit); "
            "test -n \"$socket\"; "
            "runuser -u demo -- swaymsg -s \"$socket\" exec /run/current-system/sw/bin/lock-vm-request"
        )
        try:
            # The locker only starts PAM after the compositor confirms the lock.
            machine.wait_until_succeeds(
                f"test \"$(grep -c 'responseRequired: 1' /run/user/1000/lock-vm.log 2>/dev/null || true)\" -gt {challenge_count}",
                timeout=45,
            )
        finally:
            print(machine.execute("cat /run/user/1000/lock-vm.log")[1])

    request_lock()
    machine.wait_for_text("Playing fixture", timeout=60)
    # The fixture RTC starts at 15:40 UTC, or 16:40 in Berlin.
    machine.wait_for_text("Session locked", timeout=60)
    machine.wait_for_text(r"\b16:[0-5][0-9]\b", timeout=60)
    machine.wait_for_text(r"Sunday,?\s+13\.?\s+December\s+2026", timeout=75)
    # Compare only the artwork. OCR of the small button is unreliable on
    # a bright image, and the password form and media must not affect this check.
    def artwork(name):
        path = os.path.join(machine.out_dir, name + ".png")
        machine.screenshot(path)
        pnm = subprocess.check_output(["pngtopnm", path])
        return subprocess.check_output(
            ["pamcut", "-left=176", "-top=120", "-width=360", "-height=450"],
            input=pnm,
        )

    def contains_art(pixmap):
        # pamcut retains the binary RGB PPM format. A flat compositor
        # background or failed image decoder cannot pass this assertion.
        header = pixmap.split(b"\n", 3)
        assert header[0] == b"P6" and header[2] == b"255"
        rgb = header[3]
        return len(set(zip(rgb[0::3], rgb[1::3], rgb[2::3]))) >= 32

    machine.wait_until_succeeds(
        "test -s /run/user/1000/phenix-lock/background.png", timeout=30
    )
    retry(lambda _: contains_art(artwork("phenix-lock-screen")), 30)
    blurred = artwork("phenix-lock-screen")
    assert contains_art(blurred), "Processed blurred wallpaper did not load"
    locker_pid = machine.succeed("cat /run/user/1000/lock-vm.pid").strip()

    # This invalid password also trips the desktop fixture if keys leak.
    machine.send_chars("uncovered\n")
    # Sample before the UI watchdog kills the original worker.  The
    # replacement's pipe-read state cannot explain a stalled verification.
    for delay in (1, 3, 5):
        snapshot = machine.execute(
            f"sleep {delay}; date -Ins; "
            f"ps -T -p {locker_pid} -o pid,tid,stat,wchan:36,comm; "
            f"ps --ppid {locker_pid} -o pid,ppid,stat,wchan:36,comm"
        )
        print(snapshot[1])
    try:
        machine.wait_for_text("Authentication failed", timeout=90)
    finally:
        print(machine.execute("tail -80 /run/user/1000/lock-vm.log")[1])
        print(machine.execute("ps -eo pid,ppid,stat,wchan:36,comm | grep -E '(quickshell|unix_chkpwd)'")[1])
    machine.screenshot("phenix-lock-wrong-password")
    # A rejected password leaves the desktop covered and gets a fresh
    # challenge without an extra Enter or reusing the failed response.
    machine.succeed("test -s /run/user/1000/phenix-lock/background.png")
    machine.fail("test -e /home/demo/uncovered")
    machine.wait_until_succeeds(
        "test \"$(grep -c 'responseRequired: 1' /run/user/1000/lock-vm.log)\" -ge 2", timeout=45
    )
    # Confirm a second rejection from a fresh worker, not a watchdog restart.
    machine.send_chars("uncovered\n")
    machine.wait_until_succeeds(
        "test \"$(grep -Fc 'Failed to authenticate.' /run/user/1000/lock-vm.log)\" -eq 2"
        " && test \"$(grep -c 'responseRequired: 1' /run/user/1000/lock-vm.log)\" -eq 3",
        timeout=18,
    )
    machine.fail("test -e /home/demo/uncovered")
    machine.send_chars("phenixvm")
    # The physical Y key maps to Z only when the compositor uses German XKB.
    machine.send_key("y")
    machine.send_key("ret")

    machine.wait_until_succeeds("test ! -e /run/user/1000/phenix-lock/background.png", timeout=45)
    # Positive control: the desktop sees input when actually unlocked.
    machine.send_chars("uncovered\n")
    machine.wait_for_file("/home/demo/uncovered", timeout=45)
    machine.succeed("rm /home/demo/uncovered")

    request_lock()
    assert machine.succeed("cat /run/user/1000/lock-vm.pid").strip() == locker_pid
    machine.wait_until_succeeds(
        "test \"$(grep -c 'responseRequired: 1' /run/user/1000/lock-vm.log)\" -ge 4", timeout=45
    )
    machine.send_chars("phenixvm")
    # The physical Y key maps to Z only when the compositor uses German XKB.
    machine.send_key("y")
    machine.send_key("ret")
    machine.wait_until_succeeds("test ! -e /run/user/1000/phenix-lock/background.png", timeout=45)
    machine.send_chars("uncovered\n")
    machine.wait_for_file("/home/demo/uncovered", timeout=45)
    machine.succeed("rm /home/demo/uncovered")
    # Change deployment configuration only while actually unlocked.
    machine.succeed(f"kill -TERM {locker_pid}")
    machine.wait_until_succeeds(f"! kill -0 {locker_pid}", timeout=45)
    # Exercise a refused capture independently of the successful blur above.
    machine.succeed("touch /run/user/1000/lock-vm-capture-unavailable")
    request_lock()
    retry(lambda _: contains_art(artwork("phenix-lock-fallback")), 30)
    fallback = artwork("phenix-lock-fallback")
    assert fallback != blurred
    machine.fail("test -e /run/user/1000/phenix-lock/background.png")
    machine.succeed("grep -F 'Phenix lock loaded the fallback wallpaper' /run/user/1000/lock-vm.log")
    machine.send_chars("phenixvm")
    machine.send_key("y")
    machine.send_key("ret")
    machine.wait_until_succeeds("test \"$(grep -c 'Authenticated successfully' /run/user/1000/lock-vm.log)\" -ge 3", timeout=30)
    machine.sleep(1)
    machine.send_chars("uncovered\n")
    machine.wait_for_file("/home/demo/uncovered", timeout=45)
    machine.succeed("rm /home/demo/uncovered /run/user/1000/lock-vm-capture-unavailable")
    locker_pid = machine.succeed("cat /run/user/1000/lock-vm.pid").strip()
    machine.succeed(f"kill -TERM {locker_pid}")
    machine.wait_until_succeeds(f"! kill -0 {locker_pid}", timeout=45)
    machine.succeed("printf %s wallpaper >/run/user/1000/lock-vm-mode")
    request_lock()
    retry(lambda _: contains_art(artwork("phenix-lock-wallpaper-mpris")), 30)
    original = artwork("phenix-lock-wallpaper-mpris")
    assert contains_art(original), "Opaque Rising wallpaper did not load"
    assert original != blurred, "Configured wallpaper modes rendered the same"
    assert original == fallback, "Failed capture did not render the configured opaque wallpaper"
    locker_pid = machine.succeed("cat /run/user/1000/lock-vm.pid").strip()
    machine.succeed(f"kill -KILL {locker_pid}")
    machine.send_chars("uncovered\n")
    machine.sleep(2)
    machine.fail("test -e /home/demo/uncovered")
  '';
}
