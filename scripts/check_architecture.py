"""Check the crate layers against Cargo metadata.

Each workspace package may depend only on the packages its layer allows, on
normal, build and dev edges alike. Only the native media adapter and the
desktop app may link Qt, and the domain stays free of I/O libraries.
"""
import json
import os
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent

# Allowed workspace dependencies, lowest layer first. A new package must be added here.
LAYERS = {
    "agr-domain": set(),
    "agr-platform": set(),
    "agr-places": {"agr-domain", "agr-platform"},
    "agr-takeout": {"agr-domain", "agr-platform"},
    "agr-ai": {"agr-domain", "agr-platform"},
    "agr-media": {"agr-domain", "agr-platform"},
    "agr-library": {"agr-domain", "agr-platform", "agr-places"},
    "agr-workflows": {"agr-domain", "agr-platform", "agr-places", "agr-library", "agr-takeout",
                      "agr-ai"},
    "agr-desktop": {"agr-domain", "agr-platform", "agr-places", "agr-takeout", "agr-ai",
                    "agr-media", "agr-library", "agr-workflows"},
}
QT_USERS = {"agr-media", "agr-desktop"}
QT = re.compile(r"^(?:cxx(?:-.*)?|qt(?:[-_].*)?)$")
DOMAIN_FORBIDDEN = re.compile(r"^(?:alt-ai|rusqlite|tokio|neo4j.*|neo4rs|cc)$")


def problems(packages):
    found = []
    names = {package["name"] for package in packages}
    for name in sorted(names - LAYERS.keys()):
        found.append(f"{name} has no layer in scripts/check_architecture.py")
    for package in packages:
        name = package["name"]
        allowed = LAYERS.get(name, set())
        for dependency in package["dependencies"]:
            edge = dependency["name"]
            kind = dependency["kind"] or "normal"
            if edge in names and edge not in allowed:
                found.append(f"{name} depends on {edge} ({kind})")
            if QT.match(edge) and name not in QT_USERS:
                found.append(f"{name} links Qt through {edge} ({kind})")
            if name == "agr-domain" and DOMAIN_FORBIDDEN.match(edge):
                found.append(f"agr-domain depends on {edge} ({kind})")
    return found


def main():
    metadata = json.loads(subprocess.check_output(
        [os.environ.get("CARGO", "cargo"), "metadata", "--no-deps", "--format-version", "1"],
        cwd=ROOT, text=True))
    found = problems(metadata["packages"])
    for problem in found:
        print(problem)
    print(f"Architecture boundary check: {len(metadata['packages'])} packages, {len(found)} issues")
    return bool(found)


if __name__ == "__main__":
    sys.exit(main())
