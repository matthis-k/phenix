"""Read-only, optional AccountsService metadata for the Phenix greeter."""

import json
import stat
import time
from pathlib import Path

BUS_NAME = "org.freedesktop.Accounts"
OBJECT_PATH = "/org/freedesktop/Accounts"
USER_INTERFACE = BUS_NAME + ".User"
ICON_DIRECTORIES = (Path("/var/lib/AccountsService/icons"),)
ICON_BYTES_LIMIT = 4 * 1024 * 1024
MAX_ACCOUNTS = 128
CALL_TIMEOUT_MS = 250
ACTIVATION_TIMEOUT_MS = 1_000
QUERY_BUDGET_SECONDS = 2


def avatar_uri(raw_path, directories=ICON_DIRECTORIES):
    """Allow only small, local raster images in the managed icon directory."""
    if not isinstance(raw_path, str) or not raw_path:
        return ""
    candidate = Path(raw_path)
    if not candidate.is_absolute():
        return ""
    for directory in directories:
        if not candidate.is_relative_to(directory):
            continue
        try:
            root = directory.resolve(strict=True)
            resolved = candidate.resolve(strict=True)
            if not resolved.is_relative_to(root):
                continue
            info = resolved.stat()
            if not stat.S_ISREG(info.st_mode) or info.st_size > ICON_BYTES_LIMIT:
                continue
            # AccountsService can store icons without a filename extension.
            with resolved.open("rb") as icon:
                header = icon.read(12)
            if (
                header.startswith((b"\x89PNG\r\n\x1a\n", b"\xff\xd8\xff"))
                or (header.startswith(b"RIFF") and header[8:12] == b"WEBP")
            ):
                return resolved.as_uri()
        except (OSError, RuntimeError, ValueError):
            continue
    return ""


def to_entry(properties, icon_directories=ICON_DIRECTORIES):
    if properties.get("SystemAccount", True) is not False:
        return None
    if properties.get("Locked", True) is not False:
        return None
    username = properties.get("UserName")
    if not isinstance(username, str) or not username or username.strip() != username:
        return None
    real_name = properties.get("RealName")
    display_name = real_name.strip() if isinstance(real_name, str) else ""
    return {
        "username": username,
        "displayName": display_name or username,
        "avatar": avatar_uri(properties.get("IconFile"), icon_directories),
    }


def list_accounts():
    # Keep manual sign-in usable even when the optional dependency, system bus,
    # or AccountsService cannot be reached.
    try:
        from gi.repository import Gio, GLib
    except (ImportError, ValueError):
        return []

    deadline = time.monotonic() + QUERY_BUDGET_SECONDS
    try:
        connection = Gio.bus_get_sync(Gio.BusType.SYSTEM, None)
        paths, = connection.call_sync(
            BUS_NAME, OBJECT_PATH, BUS_NAME, "ListCachedUsers", None,
            GLib.VariantType.new("(ao)"), Gio.DBusCallFlags.NONE,
            ACTIVATION_TIMEOUT_MS, None,
        ).unpack()
    except GLib.Error:
        return []

    entries = {}
    properties_request = GLib.Variant("(s)", (USER_INTERFACE,))
    properties_type = GLib.VariantType.new("(a{sv})")
    for path in paths[:MAX_ACCOUNTS]:
        remaining = int((deadline - time.monotonic()) * 1_000)
        if remaining <= 0:
            break
        try:
            properties, = connection.call_sync(
                BUS_NAME, path, "org.freedesktop.DBus.Properties", "GetAll",
                properties_request, properties_type, Gio.DBusCallFlags.NONE,
                min(remaining, CALL_TIMEOUT_MS), None,
            ).unpack()
        except GLib.Error:
            continue
        entry = to_entry(properties)
        if entry is not None:
            entries.setdefault(entry["username"], entry)
    return sorted(entries.values(), key=lambda entry: (entry["displayName"].casefold(), entry["username"]))


if __name__ == "__main__":
    print(json.dumps(list_accounts(), ensure_ascii=True))
