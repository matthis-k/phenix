"""Store only an irreversible, low-resolution derivative of the pre-lock screen."""

import io
import os
from pathlib import Path
import stat
import subprocess
import sys
import tempfile

from PIL import Image, ImageFilter

BASENAME = "background.png"
MAX_INPUT_BYTES = 8 * 1024 * 1024
MAX_INPUT_PIXELS = 4_000_000


def private_directory():
    runtime = Path(os.environ["XDG_RUNTIME_DIR"])
    if not runtime.is_absolute() or runtime.is_symlink():
        raise ValueError("Unsafe runtime directory")
    for directory in (runtime, runtime / "phenix-lock"):
        if directory != runtime:
            directory.mkdir(mode=0o700, exist_ok=True)
        mode = directory.lstat()
        if not stat.S_ISDIR(mode.st_mode) or mode.st_uid != os.getuid() or mode.st_mode & 0o077:
            raise ValueError("Unsafe runtime directory")
    return directory


def degrade_frame(source):
    if not source or len(source) > MAX_INPUT_BYTES:
        raise ValueError("Invalid capture size")
    with Image.open(io.BytesIO(source), formats=("PNG",)) as original:
        if original.width * original.height > MAX_INPUT_PIXELS:
            raise ValueError("Capture dimensions are too large")
        # No upscaled intermediate and no full-resolution file. Retain at
        # most 48x27 samples before filtering; text/controls are not preserved.
        small = original.convert("RGB")
        small.thumbnail((48, 27), Image.Resampling.BOX)
    softened = small.filter(ImageFilter.GaussianBlur(radius=2.2))
    dark = Image.new("RGB", softened.size, "#181825")
    return Image.blend(softened, dark, 0.30)


def capture(directory, grim):
    dst = directory / BASENAME
    # Failed or interrupted captures cannot show the previous desktop.
    dst.unlink(missing_ok=True)
    # The input is already scaled by grim and only travels through a pipe.
    raw = subprocess.run(
        [grim, "-s", "0.125", "-"],
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        timeout=0.55,
        check=True,
    ).stdout
    image = degrade_frame(raw)
    temp_path = None
    try:
        with tempfile.NamedTemporaryFile(dir=directory, prefix=".background-", delete=False) as handle:
            temp_path = Path(handle.name)
            image.save(handle, format="PNG")
        temp_path.replace(dst)
    finally:
        if temp_path:
            temp_path.unlink(missing_ok=True)


def main():
    if len(sys.argv) != 3 or sys.argv[2] not in ("capture", "clear"):
        return 2
    try:
        directory = private_directory()
        if sys.argv[2] == "clear":
            (directory / BASENAME).unlink(missing_ok=True)
        else:
            capture(directory, sys.argv[1])
    except (OSError, ValueError, KeyError, subprocess.SubprocessError, Image.DecompressionBombError) as error:
        # Report the failure category without logging paths, screen data or stderr.
        print(f"Lock background {sys.argv[2]} failed ({type(error).__name__})", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
