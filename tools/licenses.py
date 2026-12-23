#!/usr/bin/env python3
"""Writes THIRD-PARTY-LICENSES.txt from the packages in Cargo.lock."""
import collections, json, pathlib, subprocess

root = pathlib.Path(__file__).resolve().parent.parent
meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--locked"], cwd=root))
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
# Follow normal dependencies only: build and test tools are not distributed.
seen, todo = set(), list(meta["workspace_members"])
while todo:
    i = todo.pop()
    if i in seen:
        continue
    seen.add(i)
    todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
packages = sorted((p for p in meta["packages"] if p["id"] in seen and p["source"]), key=lambda p: (p["name"], p["version"]))

texts, missing = collections.OrderedDict(), []
listing = []
for p in packages:
    listing.append(f"{p['name']} {p['version']}: {p['license'] or 'see license file'}  {p['repository'] or ''}".rstrip())
    folder = pathlib.Path(p["manifest_path"]).parent
    files = [f for f in sorted(folder.rglob("*")) if f.is_file() and len(f.relative_to(folder).parts) <= 3
             and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE", "COPYRIGHT", "OFL", "UFL"))
             and f.suffix.lower() not in (".rs", ".py", ".html")]
    if not files:
        missing.append(p)
    for f in files:
        text = f.read_text("utf-8", "replace").strip().replace("\r\n", "\n")
        texts.setdefault(text, []).append(f"{p['name']} {p['version']}")

out = ["Pulsefern contains the open-source packages listed below, unmodified.",
       "Their source code is available from https://crates.io and the addresses shown.", "", *listing, ""]
for text, names in texts.items():
    out += ["=" * 80, "Applies to: " + ", ".join(dict.fromkeys(names)), "-" * 80, text, ""]
mit = (root / "LICENSE-MIT").read_text("utf-8").split("\n\n", 2)[2].strip()
out += ["=" * 80, "The packages below do not include a license file. Their authors, as named by the packages:", ""]
out += [f"{p['name']} {p['version']}: {', '.join(p['authors']) or 'the ' + p['name'] + ' developers'} ({p['license']})" for p in missing]
out += ["", "-" * 80, "MIT License, for those packages under it, each with the authors above as copyright holders", "", mit,
        "", "-" * 80, "Apache License 2.0", "", (root / "LICENSE-APACHE").read_text("utf-8").strip(), ""]
(root / "THIRD-PARTY-LICENSES.txt").write_text("\n".join(out), "utf-8")
others = [p["name"] for p in missing if not any(k in (p["license"] or "") for k in ("MIT", "Apache-2.0"))]
print("neither MIT nor Apache:", others or "none")
print(f"{len(packages)} packages, {len(texts)} license texts; {len(missing)} packages without a license file")
