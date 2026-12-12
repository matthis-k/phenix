"""Read-only hardware availability probe; greetd/PAM owns all verification."""

import json
import os

BUS_NAME = "net.reactivated.Fprint"
OBJECT_PATH = "/net/reactivated/Fprint/Manager"
INTERFACE = BUS_NAME + ".Manager"
TIMEOUT_MS = 1_000


def available():
    if os.environ.get("PHENIX_GREETER_FINGERPRINT") != "1":
        return False

    try:
        from gi.repository import Gio, GLib
    except (ImportError, ValueError):
        return False

    try:
        connection = Gio.bus_get_sync(Gio.BusType.SYSTEM, None)
        device, = connection.call_sync(
            BUS_NAME, OBJECT_PATH, INTERFACE, "GetDefaultDevice", None,
            GLib.VariantType.new("(o)"), Gio.DBusCallFlags.NONE, TIMEOUT_MS, None,
        ).unpack()
    except GLib.Error:
        return False
    return device.startswith("/net/reactivated/Fprint/Device/")


if __name__ == "__main__":
    print(json.dumps(available()))
