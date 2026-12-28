"""Writes THIRD_PARTY_LICENCES.txt from the libraries the program contains.

Run it after changing dependencies: python tools/third_party_licences.py
"""

import json
import pathlib
import re
import subprocess

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGET = "x86_64-pc-windows-msvc"
BAR = "=" * 78
LICENCE_FILE = re.compile(r"(licen[sc]e|copying|notice|unlicense|ofl|ufl|.*[-_.](ofl|licen[sc]e))", re.I)
NOT_SHIPPED = {"tests", "examples", "benches"}


def cargo(*args):
    return subprocess.check_output(["cargo", *args], cwd=ROOT, encoding="utf8")


def read(path):
    return path.read_text("utf8", "replace").replace("\r", "").strip()


def libraries():
    tree = cargo("tree", "--locked", "-p", "stoep-writer", "-e", "normal", "--target", TARGET, "--prefix", "none", "-f", "{p}")
    used = {tuple(re.match(r"(\S+) v(\S+)", line).groups()) for line in tree.splitlines() if line}
    packages = json.loads(cargo("metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET))["packages"]
    found = [p for p in packages if (p["name"], p["version"]) in used and p["source"]]
    return sorted(found, key=lambda p: (p["name"], p["version"]))


def licence_files(package):
    folder = pathlib.Path(package["manifest_path"]).parent
    files = [
        f
        for f in sorted(folder.rglob("*"), key=lambda f: f.relative_to(folder).as_posix())
        if f.is_file()
        and f.stat().st_size < 200_000
        and LICENCE_FILE.match(f.name)
        and f.suffix.lower() in ("", ".txt", ".md", ".mit", ".apache")
        and not NOT_SHIPPED & set(f.relative_to(folder).parts)
    ]
    # Where there is a choice, the short MIT licence is enough.
    mit = [f for f in files if "mit" in f.name.lower() and f.parent == folder]
    terms = package["license"] or ""
    if mit and "MIT" in terms and " AND " not in terms:
        return mit + [f for f in files if "notice" in f.name.lower()]
    return files


def section(name):
    return [BAR, name, BAR, ""]


def main():
    packages = libraries()
    texts, bare = {}, []
    for package in packages:
        files = licence_files(package)
        if not files:
            bare.append(package)
        for text in map(read, files):
            names = texts.setdefault(" ".join(text.split()), (text, []))[1]
            names.append(f"{package['name']} {package['version']}")

    out = ["Stoep Writer includes work by other people, under the licences below.", ""]
    out += section("Fonts and dictionaries")
    for font in ("CourierPrime", "EBGaramond"):
        out += [f"--- {font} font ---", "", read(ROOT / f"assets/fonts/{font}-OFL.txt"), ""]
    out += ["--- South African English dictionary (en_ZA), GNU LGPL 2.1 ---", ""]
    out += ["From https://github.com/LibreOffice/dictionaries. Its own notes and licence follow.", ""]
    out += [read(ROOT / "assets/dictionaries/README_en_ZA.txt"), ""]
    out += ["--- Afrikaans and isiZulu word lists, Creative Commons Attribution 4.0 ---", ""]
    out += [read(ROOT / "assets/dictionaries/README_af_zu.txt"), ""]

    out += section("Libraries")
    for p in packages:
        out.append(f"{p['name']} {p['version']}  ({p['license']})  {p['repository'] or ''}".rstrip())
    out.append("")

    out += section("Library licence texts")
    apache = [p["name"] for p in bare if "Apache-2.0" in (p["license"] or "")]
    others = [p["name"] for p in bare if p["name"] not in apache]
    out += ["These libraries come without a licence file of their own. They are used under the Apache License 2.0, whose full text is below:", "", ", ".join(apache), ""]
    if others:
        out += ["Also without a file, under the licence named in the list above, whose text is below: " + ", ".join(others), ""]
    for text, names in texts.values():
        out += ["--- " + ", ".join(sorted(set(names))) + " ---", "", text, ""]
    (ROOT / "THIRD_PARTY_LICENCES.txt").write_text("\n".join(out) + "\n", "utf8", newline="\n")
    print(f"{len(packages)} libraries, {len(texts)} licence texts")


main()
