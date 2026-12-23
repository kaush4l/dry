#!/usr/bin/env python3
"""Makes the two disks of tools an instance has (the Linux machine in the
page, unkernel/tools.js), each only read, and fetched when it is first needed:

    python    unkernel/vendor/instance-tools.erofs    Python 3 with its standard library
    bun       unkernel/vendor/instance-bun.erofs      Bun: JavaScript and TypeScript (BUN, below)

How Python's is made; Bun's is its one program and two libraries:

    Alpine's packages, each of the version and SHA-256 below
        usr/bin/python3.14, usr/lib/python3.14/…, usr/lib/libsqlite3.so.0, …
                     │  what nobody needs is left out (LEFT_OUT)
                     ▼
    instance-tools.erofs      a disk that is only read; a machine that is
        bin/ lib/ link          asked to work mounts it at /opt/tools, and
                                runs its `link` (LINK)

It is a second disk, and not part of alpine.erofs, so that a terminal
starts without waiting for it: it is fetched when a machine first works.

Another tool is one more line in PACKAGES, for each package it needs, and
its licence. The packages are Alpine's own files for the same release as alpine.erofs
(3.24, aarch64), unchanged. Before a hash was written here, the package's
signature was checked with the key in alpine.erofs (/etc/apk/keys). Alpine
removes a version when a newer one is out: then this script says which, and
its new version and hash are to be written here, checked the same way.
libssl, libcrypto, libz and musl itself are in alpine.erofs already.

The same packages give the same image, byte for byte (of one mkfs.erofs).
The licences: unkernel/vendor/instance-tools.LICENSES.txt.

    brew install erofs-utils              mkfs.erofs, 1.9 or later
    scripts/instance-image.py DIR         both; DIR keeps the packages it downloads
    scripts/instance-image.py DIR bun     only that one
"""

import hashlib
import io
import subprocess
import sys
import tarfile
import urllib.error
import urllib.parse
import urllib.request
import zipfile
import zlib
from pathlib import Path

ALPINE = "https://dl-cdn.alpinelinux.org/alpine/v3.24"
VENDOR = Path(__file__).resolve().parent.parent / "unkernel/vendor"

# Repository, package, version, SHA-256 of the .apk file.
PACKAGES = [
    ("main", "python3", "3.14.11-r0", "430933ea0553f69f602f227f6784f80c3656277372b09db084c6a905dd403872"),
    # The standard library, compiled: the disk is only read, so Python could
    # not keep what it compiles, and would do it again at every start.
    ("main", "python3-pycache-pyc0", "3.14.11-r0", "d464278303936046ceeff9e568d37afee41e2cceb9ac52a57571f77e5ef95f56"),
    ("main", "sqlite-libs", "3.54.1-r1", "16c0b81b2fc1ef923a95cdc483d938c6a0450c650b03f8c4d8ac313f2bf348d7"),
    ("main", "libffi", "3.8.3-r0", "14553e261afcc113fef929b8bc18daa00b6e3291feec774e8503843068ebe3fd"),
    ("main", "libexpat", "2.11.0-r0", "cf19455af9c5c9dcd3915294d299f743553855519431bba38577b8c4a23c4373"),
    ("main", "libbz2", "1.0.8-r6", "28cb76bb6d11d2a55c3061b5fcb2ab84996412a248b2c9fe52bb710d0a2a84e7"),
    ("main", "xz-libs", "5.8.5-r0", "1aeb4822fb375c07d32d35170993a31a1c533b270ee6f408eb0c117b65782476"),
    ("main", "mpdecimal", "4.0.1-r0", "358959600f99f58deee30ca9089c7f6f0f1bd73cc0021e321a7dbf6f735935c6"),
    ("main", "libncursesw", "6.6_p20260516-r0", "51a7aa4b3ec40b144d0801c0544e0a9f62e2a41d04b6067bb5e95786040741c6"),
    ("main", "libpanelw", "6.6_p20260516-r0", "a6912c654c821db4f8a801321709205bd482b0e515b862f2d02045e21b73d97d"),
]

PYTHON = "usr/lib/python3.14/"
# What is not taken from the packages, by how its path begins.
LEFT_OUT = [
    # A window toolkit, and what is made with it: Tk is not here.
    PYTHON + "tkinter/", PYTHON + "turtle", PYTHON + "idlelib/", PYTHON + "__pycache__/turtle",
    # pip's own installer: there is no network to install from.
    PYTHON + "ensurepip/",
    # For building Python itself, and its tests.
    PYTHON + "config-3.14-", PYTHON + "test/", PYTHON + "__phello__/", PYTHON + "lib-dynload/_test", PYTHON + "lib-dynload/_ctypes_test",
    PYTHON + "lib-dynload/_xxtestfuzz", PYTHON + "lib-dynload/xx",
    # The text of help("if"), and the pages pydoc serves.
    PYTHON + "pydoc_data/", "usr/bin/pydoc", "usr/bin/idle",
    # The stable-ABI stub, for modules built elsewhere.
    "usr/lib/libpython3.so",
]

# Run as root once the disk is mounted: puts its programs and libraries
# where the shell and the program loader look, as links, on the machine's
# own disk. What is there already, put by the person or by apk, stays.
LINK = """#!/bin/sh
link() {
  for from in "$1"/$3; do
    [ -f "$from" ] || continue
    to="$2/${from##*/}"
    [ -e "$to" ] || ln -sf "$from" "$to"
  done
}
link /opt/tools/bin /usr/local/bin '*'
link /opt/tools/lib /usr/local/lib '*.so*'
# Scripts name it so on their first line.
link /opt/tools/bin /usr/bin 'python3'
"""


# Bun, whole and unchanged, from the project's own release. Its SHA-256 is the
# one in the release's SHASUMS256.txt.asc, whose signature was checked with
# the key Bun's own Docker files name (robobun@oven.sh,
# F3DCC08A8572C0749B3E18888EAB4D40A7B22B59). A new version: write it and its
# hash here, checked the same way, and what this script prints in
# unkernel/bun.mjs. Its licences: unkernel/vendor/instance-bun.LICENSES.txt.
BUN_VERSION = "1.5.0"
BUN_SHA256 = "b5f0ded586b0df8b01e6ed6747c7e34fe3deed2f3e2a5600c5c43172b2af2d43"
BUN_NAME = "bun-linux-aarch64-musl"
BUN_RELEASE = f"https://github.com/oven-sh/bun/releases/download/bun-v{BUN_VERSION}/{BUN_NAME}.zip"
# What it is linked with, and alpine.erofs has not.
BUN_PACKAGES = [
    ("main", "libstdc++", "15.2.0-r5", "2302e766d4e4926038ec166ecb85837ee884576115236ddb565e3a5fca4a11d7"),
    ("main", "libgcc", "15.2.0-r5", "369aaa6e9d099a737bad6dd3e6c2fe7bb1547ca26d22b94ee0411228f709b403"),
]

# How each image is packed. Python is many small files, and starts often: small
# pieces. Bun is one file of 130 MB, fetched by few: the largest pieces erofs
# has make it 5 MB smaller, and its first start in a machine 0.6 s slower.
PIECES = {"python": 65536, "bun": 1048576}


def fail(words):
    sys.exit(f"instance-image: {words}")


def package(folder, repository, name, version, sha256):
    """The bytes of an Alpine package."""
    file = f"{name}-{version}.apk"
    return downloaded(folder / file, f"{ALPINE}/{repository}/aarch64/{urllib.parse.quote(file)}", sha256)


def downloaded(kept, address, sha256):
    """A file's bytes: as kept, or downloaded and kept. Its hash is checked either way."""
    if not kept.exists():
        try:
            kept.write_bytes(urllib.request.urlopen(address).read())
        except urllib.error.HTTPError as problem:
            fail(f"{address}: the server answered {problem.code}. A package of Alpine's: there is a newer version, it seems; write it in this script.")
    held = kept.read_bytes()
    if hashlib.sha256(held).hexdigest() != sha256:
        fail(f"{kept}: not the file that was checked (its SHA-256 is {hashlib.sha256(held).hexdigest()}). Delete it and try again.")
    return held


def unzipped(held):
    """An .apk is three gzip files in a row (signature, facts, files); together they are one tar."""
    whole = b""
    while held:
        one = zlib.decompressobj(wbits=31)
        whole += one.decompress(held)
        held = one.unused_data
    return whole


def place(path):
    """Where a package's file goes in the image; None when it is left out."""
    if not path.startswith("usr/") or any(path.startswith(start) for start in LEFT_OUT):
        return None
    return path.removeprefix("usr/")


def files_of(folder, packages):
    """The files of these packages that go in an image: path → (tar entry, bytes)."""
    held = {}
    for repository, name, version, sha256 in packages:
        with tarfile.open(fileobj=io.BytesIO(unzipped(package(folder, repository, name, version, sha256))), ignore_zeros=True) as files:
            for entry in files:
                path = place(entry.name)
                if path is None or entry.isdir():
                    continue
                held[path] = (entry, files.extractfile(entry).read() if entry.isfile() else b"")
    return held


def program(content):
    """A file of our own that can be run, as (tar entry, bytes)."""
    entry = tarfile.TarInfo()
    entry.mode = 0o755
    return entry, content


def same_as(name):
    """A link to `name`, beside it, as (tar entry, bytes)."""
    entry = tarfile.TarInfo()
    entry.type, entry.linkname = tarfile.SYMTYPE, name
    return entry, b""


def python(folder):
    """Everything Python's image holds."""
    return files_of(folder, PACKAGES) | {"link": program(LINK.encode())}


def bun(folder):
    """Everything Bun's image holds. It is `node` and `bunx` when it is called so."""
    release = downloaded(folder / f"{BUN_NAME}-{BUN_VERSION}.zip", BUN_RELEASE, BUN_SHA256)
    with zipfile.ZipFile(io.BytesIO(release)) as files:
        itself = files.read(f"{BUN_NAME}/bun")
    return files_of(folder, BUN_PACKAGES) | {"bin/bun": program(itself), "bin/node": same_as("bun"), "bin/bunx": same_as("bun")}


def archive(held):
    """One tar of it, folders first, all owned by root."""
    folders = {str(above) for path in held for above in Path(path).parents if str(above) != "."}
    written = io.BytesIO()
    with tarfile.open(fileobj=written, mode="w", format=tarfile.GNU_FORMAT) as files:
        for folder in sorted(folders):
            entry = tarfile.TarInfo(folder)
            entry.type, entry.mode = tarfile.DIRTYPE, 0o755
            files.addfile(entry)
        for path, (entry, content) in sorted(held.items()):
            entry.name, entry.size, entry.pax_headers = path, len(content), {}
            entry.uid = entry.gid = 0
            entry.uname = entry.gname = "root"
            files.addfile(entry, io.BytesIO(content))
    return written.getvalue()


def make(name, image, held):
    # Python takes a compiled file only when it names its source's time: the
    # files keep the times they have in the packages.
    # A fixed name and time, so the same files make the same image.
    options = ["-b4096", "-zlzma,level=109", f"-C{PIECES[name]}", "-Efragments,dedupe", "-T0", "--mkfs-time", "-U2f0c1d52-6c0e-4b0f-9b53-7f1f3d1c6a10", "-Ltools", "--quiet"]
    made = subprocess.run(["mkfs.erofs", *options, "--tar=f", str(image)], input=archive(held))
    if made.returncode != 0:
        fail("mkfs.erofs did not make the image.")
    size = sum(len(content) for _, content in held.values())
    print(f"instance-image: {image}: {len(held)} files, {size} bytes in them, {image.stat().st_size} bytes as an image, SHA-256 {hashlib.sha256(image.read_bytes()).hexdigest()}.")


IMAGES = {"python": ("instance-tools.erofs", python), "bun": ("instance-bun.erofs", bun)}


def main():
    wanted = sys.argv[2:] or list(IMAGES)
    if len(sys.argv) < 2 or not Path(sys.argv[1]).is_dir() or not all(name in IMAGES for name in wanted):
        fail(f"give the folder that keeps the downloaded packages, and which images to make ({', '.join(IMAGES)}; left out: both).")
    for name in wanted:
        file, gather = IMAGES[name]
        make(name, VENDOR / file, gather(Path(sys.argv[1])))


main()
