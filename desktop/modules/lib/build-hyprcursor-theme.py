#!/usr/bin/env python3
import json
import sys
import zipfile
from pathlib import Path


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit(f"usage: {sys.argv[0]} THEME_DIR")

    theme = Path(sys.argv[1])
    scalable = theme / "cursors_scalable"
    shape_dirs = sorted(p for p in scalable.iterdir() if p.is_dir() and not p.is_symlink())
    shapes = {p.name: p for p in shape_dirs}

    aliases: dict[str, list[str]] = {}
    for entry in sorted(scalable.iterdir()):
        if not entry.is_symlink():
            continue
        target = entry.resolve().name
        aliases.setdefault(target, []).append(entry.name)

    hyprcursors = theme / "hyprcursors"
    if hyprcursors.exists():
        for child in hyprcursors.iterdir():
            child.unlink()
    hyprcursors.mkdir(exist_ok=True)

    for name, directory in shapes.items():
        metadata_path = directory / "metadata.json"
        if not metadata_path.is_file():
            continue
        frames = json.loads(metadata_path.read_text())
        if not frames:
            raise SystemExit(f"empty metadata for {name}")
        nominal = frames[0].get("nominal_size", 24)
        lines = [
            "resize_algorithm = none",
            f"hotspot_x = {frames[0]['hotspot_x'] / nominal}",
            f"hotspot_y = {frames[0]['hotspot_y'] / nominal}",
        ]
        if name in aliases:
            lines.append("define_override = " + ";".join(aliases[name]))
        image_files = []
        for frame in frames:
            filename = frame["filename"]
            delay = frame.get("delay")
            if delay is None:
                lines.append(f"define_size = {frame.get('nominal_size', nominal)}, {filename}")
            else:
                lines.append(f"define_size = {frame.get('nominal_size', nominal)}, {filename}, {delay}")
            if filename not in image_files:
                image_files.append(filename)
        meta_text = "\n".join(lines) + "\n"

        timestamp = (1980, 1, 1, 0, 0, 0)
        with zipfile.ZipFile(hyprcursors / f"{name}.hlc", "w", zipfile.ZIP_DEFLATED) as archive:
            archive.writestr(zipfile.ZipInfo("meta.hl", date_time=timestamp), meta_text)
            for image in image_files:
                image_path = directory / image
                if not image_path.is_file():
                    raise SystemExit(f"missing cursor image {image_path}")
                archive.writestr(zipfile.ZipInfo(image, date_time=timestamp), image_path.read_bytes())

    manifest = (
        f"name = {theme.name}\n"
        "description = Breeze cursors recolored with Catppuccin accents\n"
        "version = 0.1\n"
        "author = matthis-k\n"
        "cursors_directory = hyprcursors\n"
    )
    (theme / "manifest.hl").write_text(manifest)


if __name__ == "__main__":
    main()
