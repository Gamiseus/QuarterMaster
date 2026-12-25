/** The places where a text differs from another, by lines, and putting one of them back. */

export interface Change {
  /** Its first line now, 1-based: for lines only taken away, the one that follows them. */
  line: number;
  was: string[];
  now: string[];
}

/** More steps than this apart and the middle is shown as one change. */
const LIMIT = 500;

export function changesOf(before: string, after: string): Change[] {
  if (before === after) return [];
  const a = before.split("\n");
  const b = after.split("\n");
  let top = 0;
  while (top < a.length && top < b.length && a[top] === b[top]) top++;
  let end = 0;
  while (end < a.length - top && end < b.length - top && a[a.length - 1 - end] === b[b.length - 1 - end]) end++;
  const x = a.slice(top, a.length - end);
  const y = b.slice(top, b.length - end);
  const same = common(x, y);
  const out: Change[] = [];
  let i = 0;
  let j = 0;
  for (const [p, q] of [...same, [x.length, y.length] as const]) {
    if (p > i || q > j) out.push({ line: top + j + 1, was: x.slice(i, p), now: y.slice(j, q) });
    i = p + 1;
    j = q + 1;
  }
  return out;
}

/** The lines both have, in order (Myers): pairs of places. */
function common(a: string[], b: string[]): (readonly [number, number])[] {
  const most = Math.min(a.length + b.length, LIMIT);
  let far = new Map<number, number>([[1, 0]]);
  const kept: Map<number, number>[] = [];
  for (let d = 0; d <= most; d++) {
    kept.push(new Map(far));
    for (let k = -d; k <= d; k += 2) {
      let x = k === -d || (k !== d && (far.get(k - 1) ?? -1) < (far.get(k + 1) ?? -1)) ? (far.get(k + 1) ?? 0) : (far.get(k - 1) ?? 0) + 1;
      let y = x - k;
      while (x < a.length && y < b.length && a[x] === b[y]) {
        x++;
        y++;
      }
      far.set(k, x);
      if (x >= a.length && y >= b.length) return walk(kept, a.length, b.length);
    }
  }
  return [];
}

function walk(kept: Map<number, number>[], x: number, y: number): (readonly [number, number])[] {
  const out: (readonly [number, number])[] = [];
  for (let d = kept.length - 1; d >= 0; d--) {
    const far = kept[d];
    const k = x - y;
    const from = k === -d || (k !== d && (far.get(k - 1) ?? -1) < (far.get(k + 1) ?? -1)) ? k + 1 : k - 1;
    const px = d === 0 ? 0 : (far.get(from) ?? 0);
    const py = d === 0 ? 0 : px - from;
    while (x > px && y > py) {
      x--;
      y--;
      out.push([x, y]);
    }
    x = px;
    y = py;
  }
  return out.reverse();
}

/** `text` with one place as it was. */
export function takeBack(text: string, c: Change): string {
  const lines = text.split("\n");
  lines.splice(c.line - 1, c.now.length, ...c.was);
  return lines.join("\n");
}
