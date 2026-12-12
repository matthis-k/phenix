{
  pkgs,
  greeter,
}:
pkgs.testers.runNixOSTest {
  name = "phenix-greeter";
  enableOCR = true;

  nodes.machine =
    { pkgs, ... }:
    let
      fixtureSession = pkgs.writeShellScript "greeter-fixture-session" ''
        ${pkgs.coreutils}/bin/id -un > "$HOME/phenix-session-user"
        exec ${pkgs.coreutils}/bin/sleep infinity
      '';
    in
    {
      fonts.packages = [ pkgs.dejavu_fonts ];
      virtualisation.qemu.options = [ "-vga none -device virtio-gpu-pci" ];
      virtualisation.memorySize = 2048;

      users.users.demo = {
        isNormalUser = true;
        password = "phenixvm";
      };

      services.greetd = {
        enable = true;
        settings.default_session.command = "${pkgs.cage}/bin/cage -- ${greeter}/bin/phenix-greeter ${fixtureSession}";
      };
    };

  testScript = ''
    machine.wait_for_unit("greetd.service")
    machine.wait_for_text("Phenix", timeout=120)
    machine.screenshot("phenix-greeter")

    machine.send_chars("demo\n")
    machine.wait_for_text("Password", timeout=75)
    machine.screenshot("phenix-greeter-password")

    machine.send_chars("wrong\n")
    machine.wait_for_text("Sign.in failed", timeout=75)
    machine.fail("test -e /home/demo/phenix-session-user")

    machine.send_key("ret")
    machine.wait_for_text("Password", timeout=75)
    machine.send_chars("phenixvm\n")
    machine.wait_until_succeeds("grep -qx demo /home/demo/phenix-session-user")
    machine.succeed("test \"$(stat -c %U /home/demo/phenix-session-user)\" = demo")
  '';
}
