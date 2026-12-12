from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from sessions import session_entries


class SessionsTests(unittest.TestCase):
    def catalog(self, entries):
        with tempfile.TemporaryDirectory() as root:
            directory = Path(root)
            for name, body in entries.items():
                (directory / (name + ".desktop")).write_text("[Desktop Entry]\n" + body)
            return list(session_entries(directory))

    def test_entries_preserve_quoted_arguments_and_desktop_names(self):
        found = self.catalog({
            "review": f'Type=Application\nName=Review & test\nExec={sys.executable} "two words"\nDesktopNames=Phenix;Review;\n',
        })
        self.assertEqual(found, [("review", "Review & test", [sys.executable, "two words"], "Phenix:Review")])

    def test_ineligible_and_invalid_entries_are_ignored(self):
        base = f"Type=Application\nName=Temp\nExec={sys.executable}\n"
        self.assertEqual(self.catalog({
            "hidden": base + "Hidden=true\n",
            "not-visible": base + "NoDisplay=true\n",
            "broken": base + "TryExec=/does-not-exist\n",
            "malformed": "Name=No exec\n",
        }), [])


if __name__ == "__main__":
    unittest.main()
