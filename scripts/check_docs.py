"""Verify local links in current project documentation, including headings."""
from pathlib import Path
import re
import sys
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parent.parent


def markdown(path):
    # Fenced command samples and plan templates can include illustrative links.
    source = path.read_text()
    return re.sub(r"^\s*```[^\n]*\n.*?^\s*```\s*$", "", source, flags=re.M | re.S)


def anchors(path):
    return {re.sub(r"[^\w\- ]", "", heading.lower()).replace(" ", "-")
            for heading in re.findall(r"^#{1,6} (.+)$", markdown(path), re.M)}


files = [ROOT / "README.md", ROOT / "AGENTS.md"]
files += [path for path in (ROOT / "docs").rglob("*.md") if "archive" not in path.relative_to(ROOT).parts]
problems = []
count = 0
for file in files:
    for target in re.findall(r"\]\(([^)]+)\)", markdown(file)):
        if "://" in target or target.startswith("mailto:"):
            continue
        target = target.strip("<>")
        path, _, anchor = target.partition("#")
        linked = (file.parent / unquote(path)).resolve() if path else file
        count += 1
        if not linked.exists() or (anchor and linked.suffix == ".md" and anchor not in anchors(linked)):
            problems.append(f"{file.relative_to(ROOT)}: {target}")
for problem in problems:
    print(problem)
print(f"Documentation: {len(files)} documents, {count} local links, {len(problems)} issues")
sys.exit(bool(problems))
