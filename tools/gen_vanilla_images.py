"""Writes the game's image names (the globals it loads with love.graphics.newImage) from the
decompiled sources, one per line, sorted: the list `qm faction check` and the lint check
[sprites] names against. A global the game loads from several files (`bg`, the battle's ground)
adds those files' names too, since a mod replaces each by its file name.

    python tools/gen_vanilla_images.py <decompile folder> <out file>
"""
import re, sys
from pathlib import Path

src, out = Path(sys.argv[1]), Path(sys.argv[2])
direct = re.compile(r'^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*love\.graphics\.newImage\b')
literal = re.compile(r'^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*love\.graphics\.newImage\(\s*"([^"]+)"')
looped = re.compile(r'^\s*_G\[(.+?)\]\s*=\s*love\.graphics\.newImage\b')
loop = re.compile(r'^\s*for\s+([A-Za-z_]\w*)\s*=\s*(\d+)\s*,\s*(\d+)\s*(?:,\s*\d+\s*)?do\b')
names, unresolved, files_of = set(), [], {}
for f in sorted(src.rglob("*.lua")):
    if "moonshine" in f.parts:
        continue
    lines = f.read_text(encoding="utf-8", errors="replace").splitlines()
    for i, line in enumerate(lines):
        if line.lstrip().startswith("--"):
            continue
        m = direct.match(line)
        if m:
            names.add(m.group(1))
            lm = literal.match(line)
            if lm:
                stem = lm.group(2).rsplit("/", 1)[-1].rsplit(".", 1)[0]
                files_of.setdefault(lm.group(1), set()).add(stem)
            continue
        m = looped.match(line)
        if not m:
            continue
        parts = [p.strip() for p in m.group(1).split("..")]
        vars_ = [p for p in parts if not p.startswith('"')]
        if len(vars_) != 1:
            unresolved.append(f"{f.name}:{i + 1}: {line.strip()}")
            continue
        var = vars_[0]
        bounds = None
        for j in range(i - 1, max(-1, i - 40), -1):
            lm = loop.match(lines[j])
            if lm and lm.group(1) == var:
                bounds = (int(lm.group(2)), int(lm.group(3)))
                break
        if not bounds:
            unresolved.append(f"{f.name}:{i + 1}: {line.strip()}")
            continue
        for n in range(bounds[0], bounds[1] + 1):
            names.add("".join(str(n) if p == var else p.strip('"') for p in parts))
for stems in files_of.values():
    if len(stems) > 1:
        names.update(stems)
out.write_text("".join(n + "\n" for n in sorted(names)), encoding="utf-8", newline="\n")
print(len(names), "names")
for u in unresolved:
    print("not expanded:", u)
