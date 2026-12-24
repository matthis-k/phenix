{ pkgs, greeterModule }:
let
  mkGreeter =
    autoLoginEnabled:
    { pkgs, ... }:
    let
      fixtureSession = pkgs.writeShellScript "greeter-fixture-session" ''
        printf '%s\n' "$$" > "$HOME/phenix-initial-pid"
        ${pkgs.coreutils}/bin/id -un > "$HOME/phenix-session-user"
        exec ${pkgs.coreutils}/bin/sleep infinity
      '';
      reviewSession = pkgs.writeShellScript "greeter-review-session" ''
        ${pkgs.coreutils}/bin/id -un > "$HOME/phenix-session-user"
        printf '%s\n' "$XDG_SESSION_DESKTOP" > "$HOME/phenix-session-desktop"
        exec ${pkgs.coreutils}/bin/sleep infinity
      '';
      makeEntry = name: contents: {
        name = "share/wayland-sessions/${name}";
        path = pkgs.writeText name contents;
      };
      catalog =
        (pkgs.linkFarm "greeter-vm-sessions" [
          (makeEntry "default.desktop" ''
            [Desktop Entry]
            Type=Application
            Name=Default desktop
            Exec=${fixtureSession}
          '')
          (makeEntry "review.desktop" ''
            [Desktop Entry]
            Type=Application
            Name=Review desktop
            Exec=${reviewSession}
          '')
          (makeEntry "not-installed.desktop" ''
            [Desktop Entry]
            Type=Application
            Name=Unavailable desktop
            TryExec=/does-not-exist
            Exec=${fixtureSession}
          '')
        ]).overrideAttrs
          (_: {
            passthru.providedSessions = [
              "default"
              "review"
              "not-installed"
            ];
          });
    in
    {
      imports = [ greeterModule ];
      fonts.packages = [ pkgs.dejavu_fonts ];
      virtualisation.qemu.options = [
        "-vga none -device virtio-gpu-pci"
      ]
      # Set the review clock at power-on, not through an NTP provider in the guest.
      ++ pkgs.lib.optional (!autoLoginEnabled) "-rtc base=2026-12-13T15:40:00";
      virtualisation.memorySize = 2048;

      users.users.demo = {
        description = "Demo Reviewer";
        isNormalUser = true;
        password = "phenixvmz";
      };

      services.xserver.xkb.layout = "de";
      time.timeZone = "Europe/Berlin";
      i18n.defaultLocale = "en_US.UTF-8";
      i18n.extraLocaleSettings = {
        LC_TIME = "de_DE.UTF-8";
        LC_MEASUREMENT = "de_DE.UTF-8";
        LC_NUMERIC = "de_DE.UTF-8";
      };
      services.displayManager = {
        phenix.enable = true;
        sessionPackages = [ catalog ];
        defaultSession = "default";
        autoLogin = {
          enable = autoLoginEnabled;
          user = "demo";
        };
      };
    };
in
pkgs.testers.runNixOSTest {
  name = "phenix-greeter";
  enableOCR = true;

  nodes = {
    machine = mkGreeter true;
    manual = mkGreeter false;

    automatic =
      { pkgs, ... }:
      let
        fixture = pkgs.writeShellScript "autologin-fixture" ''
          printf '%s\n' "$$" > "$HOME/phenix-autologin-pid"
          ${pkgs.coreutils}/bin/id -un > "$HOME/phenix-autologin-user"
          exec ${pkgs.coreutils}/bin/sleep infinity
        '';
        catalog =
          (pkgs.writeTextDir "share/wayland-sessions/automatic.desktop" ''
            [Desktop Entry]
            Type=Application
            Name=Automatic desktop
            Exec=${fixture}
          '').overrideAttrs
            (_: {
              passthru.providedSessions = [ "automatic" ];
            });
      in
      {
        imports = [ greeterModule ];
        fonts.packages = [ pkgs.dejavu_fonts ];
        virtualisation.qemu.options = [ "-vga none -device virtio-gpu-pci" ];
        virtualisation.memorySize = 2048;

        users.users.demo = {
          isNormalUser = true;
          hashedPassword = "!";
        };

        services.xserver.xkb.layout = "de";
        services.displayManager = {
          phenix.enable = true;
          sessionPackages = [ catalog ];
          defaultSession = "automatic";
          autoLogin = {
            enable = true;
            user = "demo";
          };
        };
      };
  };

  testScript = ''
    manual.wait_for_unit("greetd.service")
    # Keep English UI labels but prove the German 24-hour presentation on screen.
    manual.wait_for_text("Sign in", timeout=120)
    manual.wait_for_text("16:[0-5][0-9]", timeout=90)
    manual.wait_for_text(r"Sunday,?\s+13\.?\s+December\s+2026", timeout=75)
    manual.fail("test -e /home/demo/phenix-session-user")
    manual.succeed("grep -qx 'LANG=en_US.UTF-8' /etc/locale.conf")
    for category in ("LC_TIME", "LC_MEASUREMENT", "LC_NUMERIC"):
        manual.succeed(f"grep -qx '{category}=de_DE.UTF-8' /etc/locale.conf")
    manual.screenshot("phenix-greeter-autologin-disabled")
    manual.shutdown()

    automatic.wait_for_unit("greetd.service")
    automatic.wait_until_succeeds("test -f /home/demo/phenix-autologin-user")
    automatic.succeed("grep -qx demo /home/demo/phenix-autologin-user")
    automatic.succeed("test \"$(stat -c %U /home/demo/phenix-autologin-user)\" = demo")
    automatic.succeed("kill -TERM $(cat /home/demo/phenix-autologin-pid)")
    automatic.wait_for_text("Sign in", timeout=120)
    automatic.shutdown()

    # A password-protected account must also enter the initial session.
    machine.wait_for_unit("greetd.service")
    boot_id = machine.succeed("cat /proc/sys/kernel/random/boot_id").strip()
    machine.wait_until_succeeds("grep -qx demo /home/demo/phenix-session-user")
    machine.succeed("rm /home/demo/phenix-session-user")
    machine.succeed("kill -TERM $(cat /home/demo/phenix-initial-pid)")
    try:
        machine.wait_for_text("Sign in", timeout=120)
        machine.wait_for_text("Default desktop", timeout=75)
        machine.wait_for_text("Demo Reviewer", timeout=75)
    except Exception:
        print(machine.succeed("journalctl -u greetd.service -n 100 --no-pager"))
        raise
    machine.fail("test -e /home/demo/phenix-session-user")
    machine.screenshot("phenix-greeter")

    # Restarting the display manager is not a new boot.
    machine.succeed("systemctl restart greetd.service")
    machine.wait_for_unit("greetd.service")
    machine.wait_for_text("Sign in", timeout=120)
    machine.wait_for_text("Demo Reviewer", timeout=75)
    machine.fail("test -e /home/demo/phenix-session-user")

    # Let the compositor deliver focus before typing into each field.
    # This still exercises real keyboard events and actual session handoff.
    machine.send_key("alt-s")
    machine.sleep(1)
    machine.send_chars("rev")
    machine.wait_for_text("Review desktop", timeout=75)
    machine.screenshot("phenix-greeter-autocomplete")
    machine.send_key("down")
    machine.sleep(1)
    machine.send_key("ret")
    machine.sleep(1)
    machine.send_key("alt-u")
    machine.sleep(1)
    machine.send_chars("demo")
    machine.sleep(1)
    machine.send_key("ret")
    machine.wait_for_text("Password", timeout=75)
    machine.screenshot("phenix-greeter-password")

    machine.send_chars("wrong\n")
    machine.wait_for_text("Sign.in failed", timeout=75)
    # Retry directly. No extra Enter, and no password input in the username.
    machine.wait_for_text("Password", timeout=75)
    machine.screenshot("phenix-greeter-wrong-password")
    machine.fail("test -e /home/demo/phenix-session-user")

    machine.send_chars("phenixvm")
    # The physical Y key must produce Z under German XKB.
    machine.send_key("y")
    machine.send_key("ret")
    machine.wait_until_succeeds("grep -qx demo /home/demo/phenix-session-user")
    machine.succeed("grep -qx review /home/demo/phenix-session-desktop")
    machine.succeed("test \"$(stat -c %U /home/demo/phenix-session-user)\" = demo")

    # A new boot must start the default session again, even after the
    # previous manual sign-in chose a different desktop.
    machine.succeed("rm /home/demo/phenix-session-user /home/demo/phenix-initial-pid")
    machine.shutdown()
    machine.start()
    machine.wait_for_unit("greetd.service")
    assert machine.succeed("cat /proc/sys/kernel/random/boot_id").strip() != boot_id
    machine.wait_until_succeeds("grep -qx demo /home/demo/phenix-session-user", timeout=60)
    machine.succeed("kill -0 $(cat /home/demo/phenix-initial-pid)")
  '';
}
