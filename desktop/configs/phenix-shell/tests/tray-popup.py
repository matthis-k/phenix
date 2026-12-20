#!/usr/bin/env python3
"""Exercise the actual tray popup with delayed DBusMenu on a headless Wayland session."""
import asyncio
import os
from pathlib import Path
import shutil
import stat
import sys
import tempfile

from dbus_next import Variant
from dbus_next.aio import MessageBus
from dbus_next.constants import PropertyAccess
from dbus_next.errors import DBusError
from dbus_next.service import ServiceInterface, dbus_property, method


class Item(ServiceInterface):
    def __init__(self):
        super().__init__("org.kde.StatusNotifierItem")

    @dbus_property(access=PropertyAccess.READ)
    def Id(self) -> 's':
        return "phenix-tray-regression"

    @dbus_property(access=PropertyAccess.READ)
    def Title(self) -> 's':
        return "Tray regression"

    @dbus_property(access=PropertyAccess.READ)
    def Status(self) -> 's':
        return "Active"

    @dbus_property(access=PropertyAccess.READ)
    def Category(self) -> 's':
        return "ApplicationStatus"

    @dbus_property(access=PropertyAccess.READ)
    def ItemIsMenu(self) -> 'b':
        return True

    @dbus_property(access=PropertyAccess.READ)
    def IconName(self) -> 's':
        return "network-wireless"

    @dbus_property(access=PropertyAccess.READ)
    def Menu(self) -> 'o':
        return "/Menu"


class Menu(ServiceInterface):
    def __init__(self):
        super().__init__("com.canonical.dbusmenu")
        self.clicks = 0

    @dbus_property(access=PropertyAccess.READ)
    def Version(self) -> 'u':
        return 3

    @dbus_property(access=PropertyAccess.READ)
    def IconThemePath(self) -> 'as':
        return []

    @method()
    async def AboutToShow(self, item_id: 'i') -> 'b':
        # Leave the real popup open with no provider entries for several frames.
        await asyncio.sleep(0.4)
        return True

    @method()
    def GetLayout(self, parent_id: 'i', depth: 'i', properties: 'as') -> 'u(ia{sv}av)':
        children = [
            Variant("(ia{sv}av)", [i, {"label": Variant("s", label)}, []])
            for i, label in enumerate(["Fixture action", "Another action", "Third action"], 1)
        ]
        if parent_id == 0:
            return [1, [0, {"children-display": Variant("s", "submenu")}, children if depth != 0 else []]]
        if 1 <= parent_id <= len(children):
            return [1, children[parent_id - 1].value]
        raise DBusError("com.canonical.dbusmenu.Error.InvalidMenuItem", "Unknown menu item")

    @method()
    def Event(self, item_id: 'i', event: 's', data: 'v', timestamp: 'u'):
        if item_id == 1 and event == "clicked":
            self.clicks += 1


async def main(quickshell, source):
    if not os.environ.get("WAYLAND_DISPLAY"):
        raise RuntimeError("The tray popup test requires a real Wayland compositor")
    with tempfile.TemporaryDirectory(prefix="phenix-tray-popup-") as directory:
        config = Path(directory) / "config"
        shutil.copytree(source, config, ignore=shutil.ignore_patterns("tests"))
        # The packaged config is read-only in the Nix store. Make the copied
        # directories writable for the fixture entry point and cleanup.
        for path, _, _ in os.walk(config):
            os.chmod(path, os.stat(path).st_mode | stat.S_IWUSR)
        # The production popup and menu stack remain unchanged.
        shell_qml = config / "shell.qml"
        shell_qml.unlink()
        shell_qml.write_text(Path(__file__).with_name("TrayPopup.qml").read_text())
        env = dict(os.environ, QT_QPA_PLATFORM="wayland", QT_QUICK_BACKEND="software",
                   XDG_CACHE_HOME=str(Path(directory) / "cache"),
                   XDG_STATE_HOME=str(Path(directory) / "state"))
        shell = await asyncio.create_subprocess_exec(
            quickshell, "-p", str(config), env=env, stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.STDOUT,
        )
        bus = await MessageBus().connect()
        menu = Menu()
        service = "org.phenix.TrayRegression"
        await bus.request_name(service)
        bus.export("/StatusNotifierItem", Item())
        bus.export("/Menu", menu)
        try:
            for _ in range(80):
                try:
                    xml = await bus.introspect("org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher")
                    watcher = bus.get_proxy_object("org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher", xml)
                    interface = watcher.get_interface("org.kde.StatusNotifierWatcher")
                    await interface.call_register_status_notifier_item(service)
                    registered = await interface.get_registered_status_notifier_items()
                    if service + "/StatusNotifierItem" not in registered:
                        raise RuntimeError(f"Fixture missing from watcher: {registered}")
                    break
                except DBusError:
                    await asyncio.sleep(0.1)
            else:
                raise RuntimeError("Quickshell StatusNotifierWatcher did not register")
            output, _ = await asyncio.wait_for(shell.communicate(), timeout=25)
            print(output.decode(errors="replace"))
            if shell.returncode or b"TRAY_POPUP_PASS" not in output or menu.clicks != 3:
                raise RuntimeError(f"Wayland tray popup failed (clicks forwarded: {menu.clicks})")
        finally:
            bus.disconnect()
            if shell.returncode is None:
                shell.kill()
                await shell.wait()


if __name__ == "__main__":
    asyncio.run(main(*sys.argv[1:]))
