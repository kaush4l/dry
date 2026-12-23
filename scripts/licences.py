#!/usr/bin/env python3
"""Gathers the licence texts that must go where the web app goes, in one file.

    THIRD-PARTY.md, fonts/*/ (each font's text)
    every Rust crate the wasm app is built from (cargo's own list, its files)
            │
            ▼
    DIR/licences.txt        published beside index.html

    scripts/licences.py DIR

A crate that carries no licence file is named with the licence its manifest
states and where its source is. Texts that are the same are written once.
"""

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WASM = "wasm32-unknown-unknown"
NAMES = ("license", "licence", "copying", "notice", "unlicense", "copyright", "ofl")
RULE = "=" * 78


def crates():
    """Each crate the app needs at run time in a browser, with this workspace's own left out."""
    told = subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", WASM], cwd=ROOT, check=True, capture_output=True, text=True)
    all_of_it = json.loads(told.stdout)
    packages = {package["id"]: package for package in all_of_it["packages"]}
    needs = {node["id"]: [each["pkg"] for each in node["deps"] if any(kind["kind"] is None for kind in each["dep_kinds"])] for node in all_of_it["resolve"]["nodes"]}
    app = next(package["id"] for package in packages.values() if package["name"] == "dry" and package["source"] is None)
    found, waiting = set(), [app]
    while waiting:
        one = waiting.pop()
        if one not in found:
            found.add(one)
            waiting += needs[one]
    return sorted((packages[one] for one in found if packages[one]["source"]), key=lambda package: (package["name"], package["version"]))


def texts(folder):
    """The licence files of a folder, as text."""
    files = [file for file in sorted(folder.iterdir()) if file.is_file() and file.name.lower().startswith(NAMES)]
    return [file.read_text(encoding="utf-8", errors="replace").strip() for file in files]


def main():
    if len(sys.argv) != 2 or not Path(sys.argv[1]).is_dir():
        sys.exit("licences: name the folder of the build, e.g. scripts/licences.py dist")
    parts = [(ROOT / "THIRD-PARTY.md").read_text(encoding="utf-8").strip()]
    for folder in sorted((ROOT / "fonts").iterdir()):
        if folder.is_dir():
            parts += [f"Font: {folder.name}\n\n{text}" for text in texts(folder)]
    whose, bare = {}, []
    for package in crates():
        name = f"{package['name']} {package['version']}"
        found = texts(Path(package["manifest_path"]).parent)
        for text in found:
            whose.setdefault(text, []).append(name)
        if not found:
            bare.append(f"{name}: {package['license'] or 'see its source'}, https://crates.io/crates/{package['name']}/{package['version']}")
    parts += [f"Rust crates: {', '.join(names)}\n\n{text}" for text, names in whose.items()]
    parts.append("Rust crates that carry no licence file, with the licence each one's manifest states\n\n" + "\n".join(bare))
    file = Path(sys.argv[1]) / "licences.txt"
    file.write_text(f"\n\n{RULE}\n\n".join(parts) + "\n", encoding="utf-8")
    print(f"licences: {file}, {file.stat().st_size} bytes, {sum(map(len, whose.values()))} texts of crates, {len(bare)} crates with none")


main()
