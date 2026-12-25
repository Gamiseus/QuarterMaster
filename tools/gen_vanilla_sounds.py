"""Writes the game's sound catalogue from the decompiled sources: every sound the game loads with
love.audio.newSource, one line each, tab-separated:

    name  kind  folder  files  rolled  played  file

name: the global (a single sound) or the name of a numbered set (`contact` for contact1 to
contact35); kind: `single` or `pool`; folder: where its files are; files: how many; rolled: the
counts the code picks from (`randNbr(N)` after the set's name), comma-separated; played: the
functions that play it (`ai.lua:soldierAI`), comma-separated; file: the game file's name without
its extension, for a set the part before its number (`fs_` for enemyFJ1 to enemyFJ5, loaded
from fs_1.wav to fs_5.wav), which a faction's [voices] folder names its files by. The schema's `vanilla::game_sound`
reads it, and `vanilla_sounds_match_the_decompile` checks it against the decompile by the same
rules.

    python tools/gen_vanilla_sounds.py <decompile folder> <out file>
"""
import re, sys
from pathlib import Path

src, out = Path(sys.argv[1]), Path(sys.argv[2])
direct = re.compile(r'^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*love\.audio\.newSource\(\s*"([^"]+)"')
# mnbMusic: a function gives the path, the usual one last on its first line.
given = re.compile(r'^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=\s*love\.audio\.newSource\(\s*\w+\.(\w+)\(')
looped = re.compile(r'_G\[\s*"([A-Za-z_][A-Za-z0-9_]*)"\s*\.\.\s*([A-Za-z_]\w*)\s*\]\s*=\s*love\.audio\.newSource\(\s*"([^"]*)"')
loop = re.compile(r'\bfor\s+([A-Za-z_]\w*)\s*=\s*(\d+)\s*,\s*(\d+)\s*(?:,\s*\d+\s*)?do\b')
func = re.compile(r'^\s*(?:local\s+)?function\s+([\w.:]+)')
rolled_re = re.compile(r'"([A-Za-z_][A-Za-z0-9_]*)"\s*\.\.\s*randNbr\((\d+)\)')

files = [f for f in sorted(src.rglob("*.lua")) if "moonshine" not in f.parts]
texts = {f: f.read_text(encoding="utf-8", errors="replace").splitlines() for f in files}


def given_path(name):
    head = re.compile(r"^function\s+\w+\." + name + r"\(")
    for lines in texts.values():
        for i, line in enumerate(lines[:-1]):
            if head.match(line):
                paths = re.findall(r"'([^']+/[^']+)'", lines[i + 1])
                return paths[-1] if paths else None
    return None


members = {}  # global -> (folder, file, looped)
unresolved = []
for f, lines in texts.items():
    for i, line in enumerate(lines):
        if line.lstrip().startswith("--"):
            continue
        m = direct.match(line)
        g = None if m else given.match(line)
        path = m.group(2) if m else given_path(g.group(2)) if g else None
        if path:
            m = m or g
            stem = path.rsplit("/", 1)[-1].rsplit(".", 1)[0]
            members.setdefault(m.group(1), (path.rsplit("/", 1)[0] if "/" in path else "", stem, False))
            continue
        m = looped.search(line)
        if not m:
            continue
        prefix, var, path = m.group(1), m.group(2), m.group(3)
        bounds = None
        for j in range(i, max(-1, i - 40), -1):
            lm = [x for x in loop.finditer(lines[j]) if x.group(1) == var]
            if lm:
                bounds = (int(lm[-1].group(2)), int(lm[-1].group(3)))
                break
        if not bounds:
            unresolved.append(f"{f.name}:{i + 1}: {line.strip()[:100]}")
            continue
        folder = path.rsplit("/", 1)[0] if "/" in path else ""
        for n in range(bounds[0], bounds[1] + 1):
            members.setdefault(f"{prefix}{n}", (folder, path.rsplit("/", 1)[-1], True))

rolled = {}
for lines in texts.values():
    for line in lines:
        if line.lstrip().startswith("--"):
            continue
        for m in rolled_re.finditer(line):
            rolled.setdefault(m.group(1), set()).add(int(m.group(2)))

# Numbered globals make a set when there are two or more, or the code rolls the name.
by_prefix = {}
for g in members:
    m = re.match(r"^(.*?[^\d])(\d+)$", g)
    if m:
        by_prefix.setdefault(m.group(1), []).append(g)
families = {}
for prefix, gs in by_prefix.items():
    if len(gs) >= 2 or prefix in rolled:
        folder, file, looped = members[gs[0]]
        families[prefix] = ("pool", folder, len(gs), file if looped else re.sub(r"\d+$", "", file))
taken = {g for p in families for g in by_prefix[p]}
for g, (folder, file, _) in members.items():
    if g not in taken and g not in families:
        families[g] = ("single", folder, 1, file)

played = {name: set() for name in families}
for f, lines in texts.items():
    where = "?"
    for line in lines:
        fm = func.match(line)
        if fm:
            where = fm.group(1)
        if line.lstrip().startswith("--") or "newSource" in line:
            continue
        for name, (kind, _, _, _) in families.items():
            if name not in line:
                continue
            if kind == "pool":
                hit = re.search(r'"' + re.escape(name) + r'"\s*\.\.', line)
            else:
                hit = re.search(r'(?<![\w.])' + re.escape(name) + r'\s*[:.]\s*(?:play|clone)\b|_G\[\s*"' + re.escape(name) + r'"\s*\]', line)
            if hit:
                played[name].add(f"{f.name}:{where}")

rows = []
for name in sorted(families, key=str.lower):
    kind, folder, n, file = families[name]
    r = ",".join(str(x) for x in sorted(rolled.get(name, ()))) if kind == "pool" else ""
    rows.append("\t".join([name, kind, folder, str(n), r, ",".join(sorted(played[name])), file]))
out.write_text("".join(r + "\n" for r in rows), encoding="utf-8", newline="\n")
pools = sum(1 for r in rows if "\tpool\t" in r)
print(len(rows), "sounds:", pools, "sets,", len(rows) - pools, "single")
for u in unresolved:
    print("not expanded:", u)
