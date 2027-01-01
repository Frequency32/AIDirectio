#!/usr/bin/env python3
"""Collects the licences of everything that our programs contain. Most of them ask that their text comes along.

    notices.py desktop <cargo metadata.json> <node_modules> <out>     called by packages/inside.sh
    notices.py android <go list.json> <gradle dependencies.txt> <source of llama.cpp> <Gradle's files> <the font's licence> <out>
                                                                      called by android/build.sh
It fails if a part has no licence that we know, so that nothing comes in unseen.
"""
import json
import os
import re
import sys
import xml.etree.ElementTree as xml
import zipfile
from pathlib import Path

FILES = re.compile(r"^(licen[cs]e|copying|notice|unlicense|copyright)", re.I)
# These go together with GPL-3.0, the licence of AIDirectio.
FINE = {"MIT", "MIT-0", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Zlib", "0BSD", "Unlicense", "CC0-1.0", "MPL-2.0", "Unicode-3.0", "CDLA-Permissive-2.0", "BSL-1.0", "OFL-1.1"}
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""
texts = {}  # the text without its line breaks: (the text, [the parts with it])
count = 0


def add(name, *all_texts):
    global count
    count += 1
    for text in all_texts:
        text = text.replace("\r", "").strip()
        texts.setdefault(" ".join(text.split()), (text, []))[1].append(name)


def found(folder):
    """The texts beside the code, also in a folder of their own."""
    here = [f for f in sorted(Path(folder).iterdir()) if FILES.match(f.name)]
    files = [f for one in here for f in (sorted(f for f in one.iterdir() if f.suffix != ".md") if one.is_dir() else [one])]
    return [f.read_text(errors="replace") for f in files if f.is_file() and f.suffix not in (".rs", ".go", ".js", ".html", ".py")]


def check(name, words):
    """`A OR B` needs one that is fine, `A AND B` both."""
    words = (words or "").replace("/", " OR ").replace(" WITH LLVM-exception", "")

    def fine(text):
        text = text.strip()
        for way in (" AND ", " OR "):
            depth, last, parts = 0, 0, []
            for i, c in enumerate(text):
                depth += (c == "(") - (c == ")")
                if depth == 0 and text.startswith(way, i):
                    parts.append(text[last:i])
                    last = i + len(way)
            if parts:
                parts.append(text[last:])
                return (all if way == " AND " else any)(fine(p) for p in parts)
        return fine(text[1:-1]) if text.startswith("(") and text.endswith(")") else text in FINE
    if not fine(words):
        sys.exit(f"{name} has a licence that we don't know: {words!r}")


def desktop(metadata, modules):
    about = json.loads(Path(metadata).read_text())
    parts, nodes = ({p["id"]: p for p in about["packages"]}, {n["id"]: n for n in about["resolve"]["nodes"]})
    todo = [i for i in about["workspace_members"] if parts[i]["name"] in ("aidirectio", "aidirectio-helper", "aidirectio-gateway")]
    seen = set(todo)
    while todo:
        for one in nodes[todo.pop()]["deps"]:
            # What is used only for building or testing isn't inside.
            if one["pkg"] not in seen and any(kind["kind"] is None for kind in one["dep_kinds"]):
                seen.add(one["pkg"])
                todo.append(one["pkg"])
    bare = []
    for one in sorted((parts[i] for i in seen if parts[i]["source"]), key=lambda p: p["name"]):
        name = f"{one['name']} {one['version']}"
        check(name, one["license"])
        top = Path(one["manifest_path"]).parent
        here = found(top)
        # Some hold code of others, with its licence beside it. D-Bus comes from the system instead, so its copy isn't inside.
        for folder in sorted({f.parent for f in top.rglob("*") if f.is_file() and FILES.match(f.name)} - {top}):
            if one["name"] != "libdbus-sys":
                here += found(folder)
        if here:
            add(name, *here)
        else:
            bare.append((name, one))
    for name, one in bare:  # Some forget the file, and only name the licence.
        who = ", ".join(re.sub(r"\s*<.*?>", "", a) for a in one["authors"]) or f"the authors of {one['name']}"
        if "MIT" in one["license"]:
            add(name, f"Copyright (c) {who}\n\n{MIT}")
            continue
        same = next((t for t, who_has in texts.values() for w in who_has for p in parts.values() if w == f"{p['name']} {p['version']}" and p["license"] == one["license"]), None)
        if not same:
            sys.exit(f"{name} has no text for {one['license']}")
        add(name, same)
    add("The standard library of Rust", f"Copyright (c) The Rust Project Developers\n\n{MIT}")
    modules, todo, seen = Path(modules), ["svelte", "@lucide/svelte", "@tauri-apps/api", "@fontsource/marcellus", "@fontsource-variable/hanken-grotesk"], set()
    while todo:
        one = todo.pop(0)
        if one in seen or not (modules / one).is_dir():
            continue
        seen.add(one)
        about = json.loads((modules / one / "package.json").read_text())
        check(one, about["license"])
        add(f"{one} {about['version']}", *(found(modules / one) or [f"Copyright (c) the authors of {one}\n\n{MIT}"] if "MIT" in about["license"] else found(modules / one) or sys.exit(f"{one} has no text")))
        todo += about.get("dependencies", {})
    add("qr 0.7.2, in the website for devices", f"Copyright (c) 2023 Paul Miller (paulmillr.com)\n\n{MIT}")


def android(packages, gradle, llama, pom_files, font):
    modules, decoder, text, at = {}, json.JSONDecoder(), Path(packages).read_text(), 0
    while at < len(text.rstrip()):
        one, at = decoder.raw_decode(text, at)
        while at < len(text) and text[at].isspace():
            at += 1
        if one.get("Standard"):
            modules.setdefault(("Go", ""), set()).add(one["Root"])
        elif "Module" in one and "Version" in one["Module"]:
            top, here = Path(one["Module"]["Dir"]), Path(one["Dir"])
            folders = modules.setdefault((one["Module"]["Path"], one["Module"]["Version"]), {str(top)})
            while here != top:  # Some hold copies of somebody else's code, with its licence beside it.
                folders.add(str(here))
                here = here.parent
    for (name, version), folders in sorted(modules.items()):
        here = [t for folder in sorted(folders) for t in found(folder)]
        if not here:
            sys.exit(f"{name} has no licence")
        for one in here:
            if re.search(r"GNU (AFFERO )?GENERAL PUBLIC", one[:400], re.I) and "version 3" not in one[:400].lower():
                sys.exit(f"{name} has a licence that we don't know")
        add(f"{name} {version}".strip(), *here)
    llama = Path(llama)
    add("Marcellus, the letters of the titles", Path(font).read_text())
    add("llama.cpp and ggml", (llama / "LICENSE").read_text())
    add("YaRN, in ggml", f"Copyright (c) 2023 Jeffrey Quesnelle and Bowen Peng\n\n{MIT}")
    add("JSON for Modern C++", (llama / "licenses/LICENSE-jsonhpp").read_text())
    apache = next(t for t, _ in texts.values() if t.lstrip().startswith("Apache License"))
    libraries = set()
    for line in Path(gradle).read_text().splitlines():
        # Such as `group:name:1.0 -> 1.1 (*)` or `group:name:{strictly 1.0} -> 1.0 (c)`.
        if m := re.search(r"--- ([\w.-]+):([\w.-]+)(.*)", line):
            version = re.search(r"-> ([\w.-]+)", m[3]) or re.match(r":([\w.-]+)", m[3]) or sys.exit(f"No version: {line}")
            libraries.add((m[1], m[2], version[1]))
    if len(libraries) < 20:
        sys.exit("Gradle's list of libraries is missing")

    def licence(group, name, version):
        """What Maven's file about a library says, or the one above it."""
        for pom in (Path(pom_files) / group / name / version).glob("*/*.pom"):
            top = xml.parse(pom).getroot()
            at = {"m": top.tag[1:].split("}")[0]} if top.tag.startswith("{") else {"m": ""}
            said = [e.text or "" for e in top.iterfind("m:licenses/m:license/*", at)]
            above = top.find("m:parent", at)
            if said or above is None:
                return " ".join(said)
            return licence(*(above.findtext(f"m:{key}", "", at).strip() for key in ("groupId", "artifactId", "version")))
        return ""
    for group, name, version in sorted(libraries):
        said = licence(group, name, version)
        inside = []
        for jar in (Path(pom_files) / group / name / version).glob("*/*.jar"):
            with zipfile.ZipFile(jar) as packed:
                inside += [packed.read(f).decode(errors="replace") for f in packed.namelist() if re.fullmatch(r"(META-INF/)?(LICEN[CS]E|NOTICE)(\.txt|\.md)?", f, re.I)]
        if "apache" in said.lower():
            inside = inside or [apache]
        elif "MIT" not in said or not inside:
            sys.exit(f"{group}:{name} {version} has a licence that we don't know, or no text: {said!r}")
        add(f"{group}:{name} {version}", *inside)


def write(out):
    page = [f"{'AIDirectio' if sys.argv[1] == 'desktop' else 'AIDIter'} is free software under the GNU General Public License, version 3. Its source code: https://github.com/Frequency32/AIDirectio",
            f"It contains {count} parts made by others. We thank them all. These are their licences."]
    for text, names in sorted(texts.values(), key=lambda one: one[1][0].lower()):
        page += ["=" * 40 + "\n" + "\n".join(sorted(set(names), key=str.lower)), text]
    Path(out).parent.mkdir(parents=True, exist_ok=True)
    Path(out).write_text("\n\n".join(page) + "\n")
    print(f"{count} parts, {len(texts)} texts, {os.path.getsize(out) // 1000} kB")


{"desktop": desktop, "android": android}[sys.argv[1]](*sys.argv[2:-1])
write(sys.argv[-1])
