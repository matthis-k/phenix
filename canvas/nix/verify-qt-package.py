#!/usr/bin/env python3
"""Cold-launch the installed Linux application twice and inventory the code it actually loads."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import time


def open_database(pid, path):
    if not path or not path.is_file():
        return False
    # The editor retains a connection to its database even after reads complete.
    for descriptor in Path(f"/proc/{pid}/fd").iterdir():
        try:
            if descriptor.samefile(path):
                return True
        except FileNotFoundError:
            continue
    return False


def mounted_code(pid):
    exe = Path(f"/proc/{pid}/exe").resolve(strict=True)
    files = {exe}
    for line in Path(f"/proc/{pid}/maps").read_text().splitlines():
        fields = line.split(maxsplit=5)
        # Qt QML allocates JIT instructions in anonymous executable memfds.
        if len(fields) == 6 and "x" in fields[1] and fields[5].startswith("/") and not fields[5].startswith("/memfd:"):
            files.add(Path(fields[5]).resolve(strict=True))
    return exe, sorted(files)


def exercise(program, env, data, previous):
    with tempfile.TemporaryFile() as logs:
        proc = subprocess.Popen([program], env=env, stdout=logs, stderr=logs)
        try:
            for _ in range(300):
                if proc.poll() is not None:
                    logs.seek(0)
                    raise RuntimeError(f"Product exited {proc.returncode}: {logs.read().decode(errors='replace')}")
                path = next(data.rglob("default.canvas"), None)
                if open_database(proc.pid, path):
                    try:
                        with sqlite3.connect(path.as_uri() + "?mode=ro", uri=True) as db:
                            row = db.execute("SELECT version,payload FROM document WHERE id=1").fetchone()
                            integral = db.execute("PRAGMA integrity_check").fetchone() == ("ok",)
                        if row and integral and isinstance(json.loads(row[1])["objects"], list):
                            identity = (path.stat().st_ino, row)
                            if previous is not None and previous != identity:
                                raise AssertionError("Cold launch replaced or changed the saved document")
                            return identity, mounted_code(proc.pid)
                    except sqlite3.OperationalError:
                        pass   # First launch can still be committing the schema.
                time.sleep(0.1)
            logs.seek(0)
            raise RuntimeError("The installed editor did not open a complete notebook: " + logs.read().decode(errors="replace"))
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("program", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("revision")
    parser.add_argument("--closure", type=Path)
    args = parser.parse_args()
    closure = None
    if args.closure:
        listing = json.loads(args.closure.read_text())
        closure = set(listing if isinstance(listing, dict) else [item["path"] for item in listing])
    with tempfile.TemporaryDirectory() as temp:
        state = Path(temp)
        env = dict(os.environ, QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="software")
        for variable in ("XDG_RUNTIME_DIR", "XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME"):
            directory = state / variable
            directory.mkdir(mode=0o700)
            env[variable] = str(directory)
        data = Path(env["XDG_DATA_HOME"])
        first, _ = exercise(args.program.resolve(), env, data, None)
        _, (exe, code) = exercise(args.program.resolve(), env, data, first)
    entries = []
    for path in code:
        if closure is not None and not any(str(parent) in closure for parent in path.parents):
            raise RuntimeError(f"Mapped native code outside the resolved package closure: {path}")
        with path.open("rb") as stream:
            entries.append({"path": str(path), "sha256": hashlib.file_digest(stream, "sha256").hexdigest(),
                            "size": path.stat().st_size})
    if not any("libQt6Quick.so" in entry["path"] for entry in entries):
        raise RuntimeError("The packaged Qt Quick runtime was not loaded")
    args.output.write_text(json.dumps({"revision": args.revision, "executable": str(exe), "native_files": entries},
                                      indent=2) + "\n")
    print(f"Installed product created and reopened its notebook; verified {len(entries)} mapped native files")


if __name__ == "__main__":
    main()
