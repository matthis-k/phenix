import importlib.util
import io
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from PIL import Image, ImageDraw

spec = importlib.util.spec_from_file_location(
    "background", Path(__file__).resolve().parents[1] / "lock-background.py"
)
background = importlib.util.module_from_spec(spec)
spec.loader.exec_module(background)


def frame():
    canvas = Image.new("RGB", (480, 270), "#12243a")
    ImageDraw.Draw(canvas).rectangle((220, 0, 480, 270), fill="#7291c2")
    output = io.BytesIO()
    canvas.save(output, format="PNG")
    return output.getvalue()


class BackgroundTests(unittest.TestCase):
    def test_derivative_keeps_palette_but_discards_detail(self):
        image = background.degrade_frame(frame())
        self.assertEqual(image.size, (48, 27))
        self.assertNotEqual(image.getpixel((0, 0)), image.getpixel((47, 26)))

    def test_capture_writes_only_private_derivative(self):
        with tempfile.TemporaryDirectory() as name:
            directory = Path(name)
            with patch.object(background.subprocess, "run", return_value=subprocess.CompletedProcess([], 0, frame())) as run:
                background.capture(directory, "/trusted/grim")
            self.assertEqual(run.call_args.args[0], ["/trusted/grim", "-s", "0.125", "-"])
            image_path, = directory.iterdir()
            self.assertEqual(image_path.name, background.BASENAME)
            self.assertEqual(image_path.stat().st_mode & 0o777, 0o600)
            with Image.open(image_path) as image:
                self.assertEqual(image.size, (48, 27))

    def test_failure_removes_previous_capture(self):
        with tempfile.TemporaryDirectory() as name:
            directory = Path(name)
            (directory / background.BASENAME).write_bytes(b"old")
            with patch.object(background.subprocess, "run", side_effect=subprocess.TimeoutExpired("grim", 0.55)):
                with self.assertRaises(subprocess.TimeoutExpired):
                    background.capture(directory, "/trusted/grim")
            self.assertEqual(list(directory.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
