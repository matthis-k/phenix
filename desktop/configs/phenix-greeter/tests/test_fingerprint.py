import importlib.util
import os
import pathlib
import subprocess
import sys
import unittest
from unittest.mock import patch

SOURCE = pathlib.Path(__file__).resolve().parents[1] / "fingerprint.py"
SPEC = importlib.util.spec_from_file_location("phenix_greeter_fingerprint", SOURCE)
FINGERPRINT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(FINGERPRINT)


class FingerprintProbeTests(unittest.TestCase):
    def test_is_off_without_opt_in(self):
        env = os.environ.copy()
        env.pop("PHENIX_GREETER_FINGERPRINT", None)
        output = subprocess.check_output([sys.executable, SOURCE], env=env, text=True)
        self.assertEqual(output, "false\n")

    def test_unavailable_bus_is_a_password_only_machine(self):
        env = {
            **os.environ,
            "PHENIX_GREETER_FINGERPRINT": "1",
            "DBUS_SYSTEM_BUS_ADDRESS": "unix:path=/nonexistent",
        }
        output = subprocess.check_output([sys.executable, SOURCE], env=env, text=True)
        self.assertEqual(output, "false\n")

    def test_read_only_probe_on_system_bus(self):
        try:
            from gi.repository import Gio, GLib
        except ImportError:
            self.skipTest("PyGObject is not installed")

        class Bus:
            def call_sync(self, name, path, interface, method, parameters, *_):
                assert name == "net.reactivated.Fprint"
                assert path == "/net/reactivated/Fprint/Manager"
                assert interface == "net.reactivated.Fprint.Manager"
                assert method == "GetDefaultDevice"
                assert parameters is None
                return GLib.Variant("(o)", ("/net/reactivated/Fprint/Device/0",))

        with patch.dict(os.environ, {"PHENIX_GREETER_FINGERPRINT": "1"}):
            with patch.object(Gio, "bus_get_sync", return_value=Bus()) as connect:
                self.assertTrue(FINGERPRINT.available())
                connect.assert_called_once_with(Gio.BusType.SYSTEM, None)


if __name__ == "__main__":
    unittest.main()
