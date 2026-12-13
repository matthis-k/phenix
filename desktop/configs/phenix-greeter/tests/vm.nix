{
  pkgs,
  greeterModule,
}:
let
  fixture =
    { pkgs, ... }:
    let
      fixtureSession = pkgs.writeShellScript "greeter-fixture-session" ''
        ${pkgs.coreutils}/bin/id -un > "$HOME/phenix-session-user"
        printf '%s\n' "$$" > "$HOME/phenix-session-pid"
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
      i18n.defaultLocale = "en_US.UTF-8";
      i18n.extraLocaleSettings.LC_TIME = "de_DE.UTF-8";
      fonts.packages = [ pkgs.dejavu_fonts ];
      virtualisation.qemu.options = [ "-vga none -device virtio-gpu-pci" ];
      virtualisation.memorySize = 2048;

      users.users.demo = {
        description = "Demo Reviewer";
        isNormalUser = true;
        password = "phenixvmz";
      };

      services.xserver.xkb.layout = "de";
      services.displayManager = {
        phenix.enable = true;
        sessionPackages = [ catalog ];
        defaultSession = "default";
      };
    };

in
pkgs.testers.runNixOSTest {
  name = "phenix-greeter";
  enableOCR = true;
  nodes.machine = fixture;
  nodes.autologin = {
    imports = [ fixture ];
    services.displayManager.autoLogin.user = "demo";
  };

  testScript = ''
    machine.wait_for_unit("greetd.service")
    try:
        machine.wait_for_text("Sign in", timeout=120)
        machine.wait_for_text(machine.succeed("LC_TIME=de_DE.UTF-8 date +%A").strip(), timeout=75)
        machine.wait_for_text("Default desktop", timeout=75)
        machine.wait_for_text("Demo Reviewer", timeout=75)
        machine.wait_for_text("DE", timeout=75)
    except Exception:
        print(machine.succeed("journalctl -u greetd.service -n 100 --no-pager"))
        raise
    machine.screenshot("phenix-greeter")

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
    machine.fail("test -e /home/demo/phenix-session-user")

    machine.send_key("ret")
    machine.wait_for_text("Password", timeout=75)
    machine.send_chars("phenixvm")
    # The physical US Y key produces Z on a German XKB layout.
    machine.send_key("y")
    machine.send_key("ret")
    machine.wait_until_succeeds("grep -qx demo /home/demo/phenix-session-user")
    machine.succeed("grep -qx review /home/demo/phenix-session-desktop")
    machine.succeed("test \"$(stat -c %U /home/demo/phenix-session-user)\" = demo")
    autologin.start()
    autologin.wait_for_unit("greetd.service")
    autologin.wait_until_succeeds("grep -qx demo /home/demo/phenix-session-user")
    autologin.wait_for_file("/home/demo/phenix-session-pid")
    autologin.succeed("rm /home/demo/phenix-session-user; kill $(cat /home/demo/phenix-session-pid)")
    autologin.wait_for_text("Sign in", timeout=120)
    autologin.fail("test -e /home/demo/phenix-session-user")
  '';
}
