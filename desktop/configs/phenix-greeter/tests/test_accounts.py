import importlib.util
import pathlib
import tempfile
import unittest
from unittest.mock import patch

SOURCE = pathlib.Path(__file__).resolve().parents[1] / "accounts.py"
SPEC = importlib.util.spec_from_file_location("phenix_greeter_accounts", SOURCE)
ACCOUNTS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ACCOUNTS)


class AccountMetadataTests(unittest.TestCase):
    def setUp(self):
        self.user = {"UserName": "alice", "RealName": "Alice", "SystemAccount": False, "Locked": False}

    def test_only_eligible_accounts_are_listed(self):
        self.assertEqual(ACCOUNTS.to_entry(self.user), {"username": "alice", "displayName": "Alice", "avatar": ""})
        self.assertIsNone(ACCOUNTS.to_entry({**self.user, "SystemAccount": True}))
        self.assertIsNone(ACCOUNTS.to_entry({**self.user, "Locked": True}))
        self.assertIsNone(ACCOUNTS.to_entry({"UserName": "unknown"}))

    def test_display_name_falls_back_to_username(self):
        self.assertEqual(ACCOUNTS.to_entry({**self.user, "RealName": " "})["displayName"], "alice")

    def test_avatars_are_local_raster_files_in_managed_directory(self):
        with tempfile.TemporaryDirectory() as temp:
            path = pathlib.Path(temp)
            icons = path / "icons"
            icons.mkdir()
            avatar = icons / "alice"
            avatar.write_bytes(b"\x89PNG\r\n\x1a\nfixture")
            self.assertEqual(ACCOUNTS.avatar_uri(str(avatar), (icons,)), avatar.as_uri())

            outside = path / "private.png"
            outside.write_bytes(b"\x89PNG\r\n\x1a\nfixture")
            symlink = icons / "outside.png"
            symlink.symlink_to(outside)
            self.assertEqual(ACCOUNTS.avatar_uri(str(symlink), (icons,)), "")
            self.assertEqual(ACCOUNTS.avatar_uri(str(icons / ".." / outside.name), (icons,)), "")
            self.assertEqual(ACCOUNTS.avatar_uri("https://example.org/image.png", (icons,)), "")
            disguised_svg = icons / "alice.png"
            disguised_svg.write_text("<svg/>")
            self.assertEqual(ACCOUNTS.avatar_uri(str(disguised_svg), (icons,)), "")
            self.assertEqual(ACCOUNTS.avatar_uri(str(icons / "missing.png"), (icons,)), "")

    def test_large_or_non_regular_images_are_ignored(self):
        with tempfile.TemporaryDirectory() as temp:
            icons = pathlib.Path(temp)
            directory = icons / "directory.png"
            directory.mkdir()
            large = icons / "large.png"
            with large.open("wb") as file:
                file.truncate(ACCOUNTS.ICON_BYTES_LIMIT + 1)
            self.assertEqual(ACCOUNTS.avatar_uri(str(directory), (icons,)), "")
            self.assertEqual(ACCOUNTS.avatar_uri(str(large), (icons,)), "")

    def test_account_protocol_reads_canonical_metadata(self):
        try:
            from gi.repository import Gio, GLib
        except ImportError:
            self.skipTest("PyGObject is not installed")
        alice = "/org/freedesktop/Accounts/User1000"
        vanished = "/org/freedesktop/Accounts/User1001"
        locked = "/org/freedesktop/Accounts/User1002"

        class Bus:
            def call_sync(self, name, path, interface, method, parameters, *_):
                assert name == ACCOUNTS.BUS_NAME
                if method == "ListCachedUsers":
                    assert path == ACCOUNTS.OBJECT_PATH
                    assert interface == ACCOUNTS.BUS_NAME
                    return GLib.Variant("(ao)", ([alice, vanished, locked, alice],))
                assert method == "GetAll"
                assert interface == "org.freedesktop.DBus.Properties"
                assert parameters.unpack() == (ACCOUNTS.USER_INTERFACE,)
                if path == vanished:
                    raise GLib.Error("The cached user is no longer available")
                return GLib.Variant("(a{sv})", ({
                    "UserName": GLib.Variant("s", "alice"),
                    "RealName": GLib.Variant("s", "Alice Example"),
                    "Locked": GLib.Variant("b", path == locked),
                    "SystemAccount": GLib.Variant("b", False),
                },))

        with patch.object(Gio, "bus_get_sync", return_value=Bus()) as connect:
            self.assertEqual(ACCOUNTS.list_accounts(), [{"username": "alice", "displayName": "Alice Example", "avatar": ""}])
            connect.assert_called_once_with(Gio.BusType.SYSTEM, None)


if __name__ == "__main__":
    unittest.main()
