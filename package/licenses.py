"""Writes the license notices of everything that is built into the app.

Usage: python3 licenses.py TARGET OUTPUT, from the project's folder. Stops with an
error if a library has a license that it doesn't know what to do with.
"""
import json
import re
import subprocess
import sys
from pathlib import Path

target, output = sys.argv[1:]
data = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target]))
packages = {p["id"]: p for p in data["packages"]}
nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
root = data["resolve"]["root"]

# What the app needs to run, not what only builds or tests it.
needed, todo = set(), [root]
while todo:
    this = todo.pop()
    if this not in needed:
        needed.add(this)
        todo += [d["pkg"] for d in nodes[this]["deps"]
                 if any(k["kind"] is None for k in d["dep_kinds"])]
needed.remove(root)

NAME = re.compile(r"licen[sc]e|copying|notice|copyright|\bofl|\bufl", re.I)
MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""


def notices(folder):
    """The license files of a library, in its folder or further inside."""
    found = [f for f in sorted(folder.rglob("*"))
             if f.is_file() and NAME.search(f.name) and f.suffix not in (".rs", ".py", ".html")]
    return [f.read_text(errors="replace").strip() for f in found]


# Many have the same text, word for word. That is written once.
users, listed, apache = {}, [], None
missing = []
for package in sorted((packages[i] for i in needed), key=lambda p: (p["name"], p["version"])):
    name = f'{package["name"]} {package["version"]}'
    link = package["repository"] or package["homepage"] or ""
    listed.append(f'{name}: {package["license"]}  {link}'.rstrip())
    texts = notices(Path(package["manifest_path"]).parent)
    for text in texts:
        users.setdefault(text, []).append(name)
        if text.startswith("Apache License") and "END OF TERMS" in text:
            apache = apache or text
    if not texts:
        missing.append((name, package))

# Those without a text of their own get the standard one.
for name, package in missing:
    license = package["license"] or ""
    if "MIT" in license:
        who = ", ".join(re.sub(r"\s*<.*?>", "", a) for a in package["authors"])
        text = f'Copyright (c) {who or "the authors of " + package["name"]}\n\n{MIT}'
    elif "Apache-2.0" in license and apache:
        text = apache
    else:
        sys.exit(f"{name} has the license {license!r} but no text for it")
    users.setdefault(text, []).append(name)

# Rust's own library is in every program.
rust = "The Rust standard library"
listed.append(f"{rust}: MIT OR Apache-2.0  https://github.com/rust-lang/rust")
users[f"Copyright (c) The Rust Project Contributors\n\n{MIT}"] = [rust]

line = "\n\n" + "-"*78 + "\n\n"
Path(output).write_text(
    "Ferrovis is built with these libraries. Their licenses follow.\n\n" + "\n".join(listed)
    + "".join(f'{line}{", ".join(names)}\n\n{text}' for text, names in users.items()) + "\n")
print(f"{len(listed)} libraries, {len(users)} different texts")
