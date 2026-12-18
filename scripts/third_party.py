"""Prints the licenses of the libraries built into the programs for one target."""

import json
import re
import subprocess
import sys
from pathlib import Path

LICENSE_FILE = re.compile(r"(licen[sc]e|copying|notice|ofl|ufl)", re.IGNORECASE)


def main(target):
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target]
    metadata = json.loads(subprocess.check_output(command))
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}

    # Everything reachable from the workspace, test-only dependencies left out.
    ours = set(metadata["workspace_members"])
    seen, queue = set(ours), list(ours)
    while queue:
        for dep in nodes[queue.pop()]["deps"]:
            if dep["pkg"] not in seen and any(k["kind"] != "dev" for k in dep["dep_kinds"]):
                seen.add(dep["pkg"])
                queue.append(dep["pkg"])
    libraries = sorted((packages[i] for i in seen - ours), key=lambda p: (p["name"], p["version"]))

    sys.stdout.reconfigure(encoding="utf-8")
    print("MKV Subtitle Editor includes the following libraries.\n")
    texts = {}  # license text -> libraries shipping it
    for p in libraries:
        label = f"{p['name']} {p['version']}"
        print(f"{label}: {p['license'] or 'see its license file'} ({p['repository'] or 'crates.io'})")
        root = Path(p["manifest_path"]).parent
        for path in sorted(root.rglob("*")):
            if path.is_file() and LICENSE_FILE.match(path.name) and path.suffix != ".rs":
                text = path.read_text(encoding="utf-8", errors="replace").strip()
                texts.setdefault(text, []).append(f"{label} ({path.name})")
    for text, users in texts.items():
        print("\n" + "=" * 78)
        print("\n".join(users))
        print("-" * 78)
        print(text)


main(sys.argv[1])
