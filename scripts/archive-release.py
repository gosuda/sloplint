#!/usr/bin/env python3
"""Pack release files with stable timestamps and permissions.

usage: archive-release.py --mtime EPOCH OUTPUT NAME=PATH...

OUTPUT ends in .tar.gz or .zip. Members are stored sorted by NAME with the
fixed EPOCH timestamp, root ownership, and 0644 or 0755 permissions. gzip
records no file name and no time, so repacking the same member bytes always
produces the same archive. ZIP timestamps cover 1980 through 2107 UTC and
round down to the nearest even second.
"""

import gzip
import os
import shutil
import stat
import sys
import tarfile
import time
import zipfile
from pathlib import Path

USAGE = "usage: archive-release.py --mtime EPOCH OUTPUT NAME=PATH..."
ZIP_EPOCH_FLOOR = 315532800  # 1980-01-01T00:00:00Z, the earliest zip timestamp
ZIP_EPOCH_LIMIT = 4354819200


def fail(message, status=1):
    print(f"archive-release: {message}", file=sys.stderr)
    sys.exit(status)


def parse(argv):
    if len(argv) < 4 or argv[0] != "--mtime":
        fail(USAGE, status=2)
    try:
        mtime = int(argv[1])
    except ValueError:
        fail("--mtime must be an integer epoch")
    if mtime < 0:
        fail("--mtime must not be negative")
    output = argv[2]
    entries = []
    for spec in argv[3:]:
        name, separator, path = spec.partition("=")
        if not separator or not name or not path:
            fail(f"member '{spec}' must be NAME=PATH")
        entries.append((name, path))
    names = [name for name, _ in entries]
    if len(set(names)) != len(names):
        fail("member names must be unique")
    for _, path in entries:
        if not os.path.isfile(path):
            fail(f"missing member file {path}")
    destination = Path(output)
    if destination.exists() and any(destination.samefile(path) for _, path in entries):
        fail(f"output aliases member file: {output}")
    return mtime, output, sorted(entries)


def member_mode(path):
    return 0o755 if os.stat(path).st_mode & 0o111 else 0o644


def write_tar_gz(output, mtime, entries):
    with (
        open(output, "wb") as raw,
        gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0) as gz,
        tarfile.open(fileobj=gz, mode="w", format=tarfile.GNU_FORMAT) as archive,
    ):
        for name, path in entries:
            info = tarfile.TarInfo(name)
            info.size = os.path.getsize(path)
            info.mtime = mtime
            info.mode = member_mode(path)
            info.uid = info.gid = 0
            info.uname = info.gname = ""
            with open(path, "rb") as source:
                archive.addfile(info, source)


def write_zip(output, mtime, entries):
    if mtime < ZIP_EPOCH_FLOOR:
        fail("--mtime must be 1980-01-01 or later for zip archives")
    if mtime >= ZIP_EPOCH_LIMIT:
        fail("--mtime must be before 2108-01-01 for zip archives")
    date_time = time.gmtime(mtime)[:6]
    with zipfile.ZipFile(output, "w") as archive:
        for name, path in entries:
            info = zipfile.ZipInfo(name, date_time=date_time)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.create_system = 3
            info.external_attr = (stat.S_IFREG | member_mode(path)) << 16
            with open(path, "rb") as source, archive.open(info, "w") as sink:
                shutil.copyfileobj(source, sink)


def main(argv):
    mtime, output, entries = parse(argv)
    if output.endswith(".tar.gz"):
        write_tar_gz(output, mtime, entries)
    elif output.endswith(".zip"):
        write_zip(output, mtime, entries)
    else:
        fail(f"unsupported archive {output}")


if __name__ == "__main__":
    main(sys.argv[1:])
