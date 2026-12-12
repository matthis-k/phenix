# Desktop interoperability

Phenix uses the DE-independent protocol or implementation first. Keep
display, ranking and workflow choices in QML; avoid matching on application
names or writing a second parser for an existing desktop specification.

| Surface | Owning interface | Verification and scope |
| --- | --- | --- |
| App discovery and launch | Desktop Entry, Base Directory, GIO | Product fixtures cover visibility, masking, IDs, field codes, live updates and D-Bus actions. Ranking is Phenix-specific. Verify client focus/startup activation separately. |
| File and URI opening | GIO and system MIME associations | Use the registered handler. Web search sends a percent-encoded HTTPS URI, not a string or command to a particular browser. Test with alternate handlers on a real host. |
| Terminal | `xdg-terminal-exec` | Shell and compositor terminal shortcuts use the selected terminal. Do not invent a fallback tied to a specific terminal. |
| Graphical program scopes | UWSM, with direct fallback outside UWSM | Desktop Entry launches, file/URI opens and terminal commands share one launcher. D-Bus-activated applications remain owned by their bus/systemd service. Compare real session teardown with standalone behavior. |
| Lock and session services | logind and UWSM | Lock is only reported as confirmed when logind reports LockedHint. The host still needs a locker and verified authentication; the shell does not change PAM, credentials or linger. |
| Notifications | Quickshell's FreeDesktop server | Probe the real D-Bus endpoint for capability flags, replacement, expiry, and close reason in CI. Rich body markup is not advertised. |
| Media | MPRIS through Quickshell | Two independent fixture clients verify current-player selection; hardware media keys target the same primary player as Overview. Keep optional controls capability-driven. |
| Tray | Quickshell StatusNotifier and DBusMenu | Retain standard item registration and menu delegation. Custom application menus not exported on D-Bus cannot be restyled by Phenix. Legacy XEmbed is outside this tray's contract. |
| Portals and desktop autostart | Hyprland + GTK through xdg-desktop-portal; UWSM/systemd XDG autostart | The vendor configuration already routes to the paired Hyprland backend with GTK fallback. A Hyprland login/logout smoke with a sandboxed app and desktop autostart overrides remains required. Sway tests do not establish this. |

Run the repository's `nix run .#phenix-maintenance -- test` gate. The desktop
fixture runs on an isolated Wayland compositor and D-Bus session; it does not
exercise the machine's installed generation. No feature should claim support
for a capability that it cannot fulfill just because another desktop has it.

To opt into primary/middle click and wheel forwarding for tray apps, set
`phenix.de.shell.trayNativeActions = true;` in Home Manager. The default is
still menu-only. With native actions enabled, right click opens an exported
menu, while an item marked menu-only still opens with left click. Phenix does
not attempt to restyle menus the app draws itself.
