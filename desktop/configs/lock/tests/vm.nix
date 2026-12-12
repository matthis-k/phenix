{
  pkgs,
  quickshell,
}:
pkgs.testers.runNixOSTest {
  name = "phenix-lock-screen";
  enableOCR = true;

  nodes.machine =
    { pkgs, ... }:
    let
      desktop = pkgs.writeShellScript "lock-vm-desktop" ''
        printf '\nPhenix desktop fixture\n'
        while IFS= read -r line; do
          if [[ "$line" == uncovered ]]; then
            ${pkgs.coreutils}/bin/touch "$HOME/uncovered"
          fi
        done
      '';
      lock = pkgs.writeShellScript "lock-vm-locker" ''
        printf '%s\n' "$$" > "$XDG_RUNTIME_DIR/lock-vm.pid"
        exec ${pkgs.lib.getExe quickshell} -p ${../.}
      '';
      swayConfig = pkgs.writeText "lock-vm-sway.conf" ''
        output * bg #181824 solid_color
        exec ${pkgs.foot}/bin/foot --font=monospace:size=18 ${desktop}
        bindsym F8 exec ${lock}
      '';
      swaySession = pkgs.writeShellScript "lock-vm-session" ''
        export WLR_RENDERER=pixman
        exec ${pkgs.sway}/bin/sway -c ${swayConfig}
      '';
    in
    {
      fonts.packages = [ pkgs.dejavu_fonts ];
      virtualisation.qemu.options = [ "-vga none -device virtio-gpu-pci" ];
      virtualisation.memorySize = 2048;

      users.users.demo = {
        uid = 1000;
        isNormalUser = true;
        password = "phenixvm";
      };
      security.pam.services.phenix-lock.allowNullPassword = false;

      services.greetd = {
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

  testScript = ''
    machine.wait_for_text("Phenix desktop fixture", timeout=120)
    machine.send_key("F8")
    machine.wait_for_text("Session locked", timeout=40)
    machine.wait_for_text("Password", timeout=30)
    machine.screenshot("phenix-lock-screen")

    machine.send_chars("wrong\n")
    machine.wait_for_text("Authentication failed", timeout=30)
    machine.send_key("tab")
    machine.send_key("ret")
    machine.wait_for_text("Unlock", timeout=30)
    machine.send_chars("phenixvm\n")
    machine.wait_for_text("Phenix desktop fixture", timeout=30)

    # Positive control: the desktop sees input when actually unlocked.
    machine.send_chars("uncovered\n")
    machine.wait_for_file("/home/demo/uncovered")
    machine.succeed("rm /home/demo/uncovered")

    machine.send_key("F8")
    machine.wait_for_text("Session locked", timeout=30)
    machine.succeed("kill -KILL $(cat /run/user/1000/lock-vm.pid)")
    machine.send_chars("uncovered\n")
    machine.sleep(2)
    machine.fail("test -e /home/demo/uncovered")
  '';
}
