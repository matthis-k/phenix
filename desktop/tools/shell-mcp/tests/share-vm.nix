# The server on a real Hyprland desktop: what the person picks in the share
# dialog is all that an agent sees and reaches. A script picks for the person.
{ pkgs, shell-mcp }:
let
  picker = pkgs.writeShellScript "picker" ''
    choice="$(cat /tmp/choice)"
    [[ "$choice" != wait ]] || exec sleep 1000
    if [[ "$choice" == window:* ]]; then
      # The window with this title.
      before="''${XDPH_WINDOW_SHARING_LIST%%"[HT>]''${choice#window:}[HE>]"*}"
      before="''${before%"[HC>]"*}"
      choice="window:''${before##*"[HA>]"}"
    fi
    [[ -z "$choice" ]] || echo "[SELECTION]/$choice"
  '';
in
pkgs.testers.runNixOSTest {
  name = "phenix-share";

  nodes.machine =
    { pkgs, ... }:
    {
      virtualisation = {
        cores = 4;
        memorySize = 4096;
        qemu.options = [ "-vga none -device virtio-gpu-pci" ];
      };
      users.users.demo = {
        isNormalUser = true;
        uid = 1000;
      };
      programs.hyprland = {
        enable = true;
        portalPackage = import ../../../modules/nixos/hyprland/share-picker.nix {
          inherit pkgs;
          portal = pkgs.xdg-desktop-portal-hyprland;
          inherit picker;
          seconds = 10;
        };
      };
      services.pipewire = {
        enable = true;
        wireplumber.enable = true;
      };
      services.greetd = {
        enable = true;
        settings.default_session = {
          command = "start-hyprland";
          user = "demo";
        };
      };
      environment.systemPackages = [
        pkgs.foot
        pkgs.jq
        pkgs.python3
        shell-mcp
      ];
      fonts.packages = [ pkgs.dejavu_fonts ];
      systemd.tmpfiles.rules =
        let
          configuration = pkgs.writeText "hyprland.lua" ''
            hl.monitor({ output = "", mode = "1280x800", position = "0x0", scale = 1 })
            hl.config({
              animations = { enabled = false },
              misc = { disable_hyprland_logo = true, disable_splash_rendering = true },
            })
            hl.bind("CTRL + ALT + T", hl.dsp.exec_cmd("touch /tmp/shortcut"))
            hl.on("hyprland.start", function()
              hl.exec_cmd("foot --title=mine sh -c 'cat > /tmp/mine'")
              hl.exec_cmd("sleep 5; foot --title=other sh -c 'cat > /tmp/other'")
            end)
          '';
        in
        [
          "d /home/demo/.config 0755 demo users"
          "d /home/demo/.config/hypr 0755 demo users"
          "L+ /home/demo/.config/hypr/hyprland.lua - - - - ${configuration}"
        ];
    };

  testScript = ''
    machine.wait_for_unit("greetd.service")
    machine.wait_until_succeeds("test -e /tmp/other", timeout=300)
    machine.screenshot("desktop")
    machine.succeed("install -d -o demo /tmp/pictures")
    try:
        print(machine.succeed(
            "runuser -u demo -- python3 ${./.}/share.py shell-mcp /tmp/pictures 2>&1", timeout=900
        ))
    except Exception:
        print(machine.execute("journalctl -n 120 --no-pager")[1])
        raise
    finally:
        machine.copy_from_machine("/tmp/pictures")
  '';
}
