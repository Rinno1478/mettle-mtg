#!/usr/bin/env python3
"""List the wikilinks in the Obsidian vault whose target cannot be found.

Usage:
    python -I tools/vault/check_links.py [docs_dir]

Reads every `.md` file under docs_dir (default `docs`, hidden folders such as `.obsidian` skipped) and
picks up `[[target]]`, `[[target|shown]]`, `[[target#heading]]` and `![[target]]`. Text inside fenced
code blocks and inline code spans is not read. A target resolves, as in Obsidian, when some file under
docs_dir is named `<target>.md` or `<target>` (a target with its extension, such as a `.base` file), or
when `<target>` or `<target>.md` exists as a path relative to docs_dir or to the linking file's folder.
Names are compared without regard to case, as Obsidian does.

Prints one `file<TAB>target` line per broken link (file as docs_dir/relative/path, each pair once),
sorted, UTF-8 with LF line ends. The exit code is always 0. Standard library only.
"""

import re
import sys
from pathlib import Path

FENCE = re.compile(r"^\s*(`{3,}|~{3,})")
INLINE_CODE = re.compile(r"(`+)(?:.+?)\1")
WIKILINK = re.compile(r"!?\[\[([^\[\]]+?)\]\]")


def markdown_files(root):
    for path in sorted(root.rglob("*")):
        rel = path.relative_to(root)
        if any(part.startswith(".") for part in rel.parts):
            continue
        if path.is_file():
            yield path


def link_targets(text):
    """Yields the targets of the wikilinks in text, outside code."""
    fence = None
    for line in text.splitlines():
        m = FENCE.match(line)
        if fence is not None:
            if m and m.group(1)[0] == fence[0] and len(m.group(1)) >= len(fence):
                fence = None
            continue
        if m:
            fence = m.group(1)
            continue
        line = INLINE_CODE.sub("", line)
        for link in WIKILINK.finditer(line):
            target = re.split(r"[|#]", link.group(1), maxsplit=1)[0]
            target = target.rstrip("\\").strip()
            if target:
                yield target


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    root = Path(argv[0] if argv else "docs")
    files = list(markdown_files(root))
    names = {p.name.lower() for p in files}
    paths = {p.relative_to(root).as_posix().lower() for p in files}

    def resolves(target, source):
        t = target.replace("\\", "/").lower()
        if t in names or t + ".md" in names:
            return True
        if t in paths or t + ".md" in paths:
            return True
        here = source.parent.relative_to(root).as_posix().lower()
        rel = t if here == "." else f"{here}/{t}"
        return rel in paths or rel + ".md" in paths

    broken = set()
    for path in files:
        if path.suffix.lower() != ".md":
            continue
        text = path.read_text(encoding="utf-8")
        for target in link_targets(text):
            if not resolves(target, path):
                broken.add((path.as_posix(), target))

    out = "".join(f"{f}\t{t}\n" for f, t in sorted(broken))
    sys.stdout.buffer.write(out.encode("utf-8"))
    return 0


if __name__ == "__main__":
    main()
    sys.exit(0)
