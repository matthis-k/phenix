{
  pkgs,
  lockerService,
  lockAction,
}:
let
  loginctl = "${pkgs.systemd}/bin/loginctl";
  systemctl = "${pkgs.systemd}/bin/systemctl";
  setLockedHint = "${pkgs.systemd}/bin/busctl --system call org.freedesktop.login1 /org/freedesktop/login1/session/auto org.freedesktop.login1.Session SetLockedHint b";
in
# hypridle 0.1.7 looks up its default configuration for include tracking
# even with --config. Give the service one file for both lookups.
pkgs.writeTextDir "hypr/hypridle.conf" ''
  general {
      lock_cmd = ${systemctl} --user ${lockAction} ${lockerService}.service
      on_lock_cmd = ${setLockedHint} true
      on_unlock_cmd = ${setLockedHint} false
      before_sleep_cmd = ${loginctl} lock-session auto
      inhibit_sleep = 3
  }
''
