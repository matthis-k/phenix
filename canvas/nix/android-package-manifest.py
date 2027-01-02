#!/usr/bin/env python3
"""Bind a verified preview APK, its native libraries and both runtime tests to one revision."""
import argparse
import hashlib
import json
from pathlib import Path
import zipfile


def digest(stream):
    return hashlib.file_digest(stream, "sha256").hexdigest()


def inventory(apk, revision, abi):
    with apk.open("rb") as stream:
        checksum = digest(stream)
    libraries = []
    with zipfile.ZipFile(apk) as package:
        for entry in sorted(package.infolist(), key=lambda item: item.filename):
            if entry.filename.startswith("lib/") and entry.filename.endswith(".so"):
                with package.open(entry) as stream:
                    libraries.append({"path": entry.filename, "size": entry.file_size, "sha256": digest(stream)})
    return {"revision": revision, "abi": abi, "sha256": checksum, "size": apk.stat().st_size,
            "native_libraries": libraries}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("record", "verify"))
    parser.add_argument("apk", type=Path)
    parser.add_argument("manifest", type=Path)
    parser.add_argument("revision")
    parser.add_argument("abi", choices=("x86_64", "arm64-v8a"))
    parser.add_argument("kit_avformat", nargs="?", type=Path)
    parser.add_argument("--plugin-list", type=Path,
                        help="Resolved build plugin list; media requires libavformat")
    args = parser.parse_args()
    result = inventory(args.apk, args.revision, args.abi)
    if args.action == "record":
        if args.kit_avformat is None:
            parser.error("record requires the Qt kit's libavformat.so")
        # A media-free composition can omit the codec. If it is bundled for
        # any reason, it must still be the exact aligned Qt kit binary.
        media_required = True
        if args.plugin_list is not None:
            plugins = json.loads(args.plugin_list.read_text(encoding="utf-8"))
            if not isinstance(plugins, list) or not all(isinstance(item, str) for item in plugins):
                parser.error("plugin list must be an array of plugin IDs")
            media_required = "media" in plugins
        avformat = [lib for lib in result["native_libraries"]
                    if lib["path"] == f"lib/{args.abi}/libavformat.so"]
        if not avformat and media_required:
            parser.exit(1, "The media composition requires libavformat.so in the APK\n")
        if avformat:
            with args.kit_avformat.open("rb") as stream:
                expected = digest(stream)
            if len(avformat) != 1 or avformat[0]["sha256"] != expected:
                parser.exit(1, "The packaged libavformat differs from the aligned Qt kit binary\n")
        args.manifest.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    elif json.loads(args.manifest.read_text(encoding="utf-8")) != result:
        parser.exit(1, "APK, ABI or source revision differs from the build manifest\n")
    print(f"{args.abi} {args.revision} APK SHA-256 {result['sha256']}")


if __name__ == "__main__":
    main()
