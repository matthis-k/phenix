#!/usr/bin/env python3
"""Check all native libraries in an Android APK for 16 KiB ELF load alignment."""

import argparse
import struct
import sys
import zipfile

PAGE_SIZE = 16384
ANDROID_ELF_MACHINES = {"arm64-v8a": 183, "x86_64": 62}


def check_load_segments(stream, size, abi):
    # Both shipped targets are little-endian ELF64. Android maps PT_LOAD, not
    # ELF sections; ZIP entry alignment is checked separately by zipalign.
    header_format = struct.Struct("<16sHHIQQQIHHHHHH")
    program_format = struct.Struct("<IIQQQQQQ")
    if size < header_format.size:
        raise ValueError("truncated ELF header")
    ident, elf_type, machine, _, _, offset, _, _, _, entry_size, count, *_ = (
        header_format.unpack(stream.read(header_format.size))
    )
    if ident[:7] != b"\x7fELF\x02\x01\x01" or elf_type != 3:
        raise ValueError("expected a little-endian ELF64 shared library")
    if machine != ANDROID_ELF_MACHINES[abi]:
        raise ValueError(f"ELF machine {machine} does not match {abi}")
    if (
        entry_size != program_format.size
        or not 0 < count < 0xFFFF
        or not header_format.size <= offset <= size - count * entry_size
    ):
        raise ValueError("invalid ELF program header table")

    stream.seek(offset)
    loads = 0
    for index in range(count):
        kind, _, file_offset, address, _, file_size, mem_size, alignment = (
            program_format.unpack(stream.read(entry_size))
        )
        if kind != 1:  # PT_LOAD
            continue
        loads += 1
        if (
            alignment < PAGE_SIZE
            or alignment & (alignment - 1)
            or (file_offset - address) % alignment
        ):
            raise ValueError(f"PT_LOAD {index} is not 16 KiB compatible "
                             f"(offset={file_offset:#x}, vaddr={address:#x}, align={alignment:#x})")
        if file_size > mem_size or file_offset + file_size > size:
            raise ValueError(f"PT_LOAD {index} exceeds ELF file bounds")
    if not loads:
        raise ValueError("no PT_LOAD segments")


def check_apk(path, abi):
    checked = 0
    failures = []
    names = set()
    with zipfile.ZipFile(path) as apk:
        for info in apk.infolist():
            parts = info.filename.split("/")
            if parts[0] != "lib" or not parts[-1].endswith(".so"):
                continue
            checked += 1
            if len(parts) != 3 or parts[1] != abi or info.filename in names:
                failures.append(f"{info.filename}: unexpected layout, ABI or duplicate entry")
                continue
            names.add(info.filename)
            try:
                with apk.open(info) as native:
                    check_load_segments(native, info.file_size, abi)
            except (OSError, EOFError, ValueError, struct.error, zipfile.BadZipFile) as error:
                failures.append(f"{info.filename}: {error}")
    if not checked:
        failures.append("No native libraries found")
    return checked, failures


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("apk")
    parser.add_argument("abi", choices=ANDROID_ELF_MACHINES)
    args = parser.parse_args()
    try:
        checked, failures = check_apk(args.apk, args.abi)
    except (OSError, zipfile.BadZipFile) as error:
        parser.exit(1, f"{args.apk}: {error}\n")
    for failure in failures:
        print(failure, file=sys.stderr)
    print(f"{args.abi}: {checked} native libraries checked; {len(failures)} failures")
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
