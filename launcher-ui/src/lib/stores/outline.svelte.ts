import { call } from "../api";
import { commands, type EngineDiagnostic, type EngineOutline, type EngineThing, type FieldEdit, type GameThings, type QmEvent, type ThingKind } from "../bindings";
import { GAME_KIND, GROUPS, gameRows, isFile, isTable, groupOf, linesOf, pictureOf, rowsOf, toolOf, unsided, words, type Row } from "../engine/things";
import { changesIn, TABLE_KINDS } from "../engine/table";
import { gameKindsOf, numberEdits, numberText, partsOf, split, type Part } from "../engine/inspect";
import { getAt, isObj, type Json, type Obj } from "../engine/mapedit";
import { t } from "../i18n.svelte";
import { engine } from "./engine.svelte";
import { layout } from "./layout.svelte";
import { plugins } from "./plugins.svelte";
import { sessions } from "./sessions.svelte";
import { mapEdits } from "./mapedits.svelte";
import { structures } from "./structures.svelte";
import { sameRef, studio } from "./studio.svelte";
import { vehicleEdits } from "./vehicles.svelte";

export const kindLabel = (k: ThingKind): string => t(`modengine.kind.${k}`);

/** What the open mod adds to the game or changes in it, read from its files as they are in the
 * editor, and which of it is picked. */
class OutlineStore {
  data = $state.raw<EngineOutline | null>(null);
  folder = $state<string | null>(null);
  /** The game's things, read once for each kind asked for. */
  game = $state.raw<Partial<Record<ThingKind, GameThings>>>({});
  /** The row the inspector shows, by its key. */
  picked = $state<string | null>(null);
  /** The entry of one of its lists the inspector is to have open. */
  unfold = $state.raw<{ list: string; at: number } | null>(null);
  /** The game's things stand among the mod's. */
  withGame = $state(false);
  /** Rows the last example added, marked until something else is added. */
  fresh = $state.raw<ReadonlySet<string>>(new Set());
  /** Bumped with each reading: what shows a file's values reads them again. */
  rev = $state(0);
  /** The values copied from a thing, by the table they are of. */
  copied = $state.raw<{ of: string; group: ThingKind; parts: { table: string; edits: FieldEdit[] }[] } | null>(null);
  #asked = new Map<ThingKind, Promise<void>>();
  #seq = 0;

  readonly mine = $derived.by(() => (this.data ? rowsOf(this.data, this.game, nameless, ofSide) : new Map<ThingKind, Row[]>()));

  rows(group: ThingKind): Row[] {
    const mine = this.mine.get(group) ?? [];
    return this.withGame ? [...mine, ...this.games(group)] : mine;
  }

  /** The game's things of a group the mod leaves alone. */
  games(group: ThingKind): Row[] {
    return gameRows(group, this.game, this.mine.get(group) ?? [], ofSide);
  }

  /** A row by its key, also one of the game's. */
  byKey(key: string): Row | null {
    const group = key.slice(0, key.indexOf(":")) as ThingKind;
    return (this.mine.get(group) ?? []).find((r) => r.key === key) ?? this.games(group).find((r) => r.key === key) ?? null;
  }

  readonly row = $derived.by((): Row | null => {
    const key = this.picked;
    if (!key) return null;
    const group = key.slice(0, key.indexOf(":")) as ThingKind;
    const mine = this.mine.get(group) ?? [];
    return this.byKey(key) ?? mine.find((r) => `${group}:${r.replaces}` === key || r.key === unsided(key)) ?? null;
  });

  /** Fast checks of what is typed, then the last full check's findings not already among them. */
  readonly problems = $derived.by((): EngineDiagnostic[] => {
    const out: EngineDiagnostic[] = [];
    const seen = new Set<string>();
    // What the full check found and the fast one finds too is dropped once the fast one is done with it.
    const over = new Set(engine.files.flatMap((f) => [...(f.said ?? [])].map((m) => `${f.path}|${m}`)));
    const full = (engine.lint?.diagnostics ?? []).filter((d) => !over.has(`${d.path}|${d.message}`));
    for (const d of [...engine.files.flatMap((f) => f.problems), ...full, ...plugins.problems]) {
      const key = `${d.path}|${d.line}|${d.message}`;
      if (!seen.has(key)) out.push(d);
      seen.add(key);
    }
    // By file, those with errors first; in a file the errors, then down its lines.
    const rank = { error: 0, warning: 1, info: 2 } as const;
    const worst = new Map<string, number>();
    for (const d of out) worst.set(d.path ?? "", Math.min(worst.get(d.path ?? "") ?? 2, rank[d.severity]));
    return out.sort((a, b) => (worst.get(a.path ?? "") ?? 2) - (worst.get(b.path ?? "") ?? 2) || (a.path ?? "").localeCompare(b.path ?? "") || rank[a.severity] - rank[b.severity] || (a.line ?? 0) - (b.line ?? 0));
  });

  /** Shows a mistake: its file, at its line. */
  async goTo(d: EngineDiagnostic | undefined): Promise<void> {
    if (!d?.path) return;
    const path = d.path;
    await engine.open(path).catch(() => {});
    if (d.line === null) return;
    engine.jumpTo(path, d.line, d.column);
    this.follow(path, d.line);
  }

  /** The thing whose lines a line is in, the innermost. */
  at(path: string, line: number): Row | null {
    let best: { r: Row; size: number } | null = null;
    for (const rows of this.mine.values())
      for (const r of rows)
        for (const x of r.things) {
          if (x.file !== path || x.line === 0 || line < x.line || line > x.end_line) continue;
          if (!best || x.end_line - x.line < best.size) best = { r, size: x.end_line - x.line };
        }
    return best?.r ?? null;
  }

  /** Picks the thing a line belongs to, for the Inspector to go along with the text. */
  follow(path: string, line: number): void {
    const r = this.at(path, line);
    if (r && r.key !== this.picked) this.pick(r);
  }

  async read(): Promise<void> {
    const folder = engine.folder;
    const seq = ++this.#seq;
    if (folder !== this.folder) {
      this.data = null;
      this.picked = folder ? (sessions.of(folder)?.picked ?? null) : null;
      this.fresh = new Set();
      this.folder = folder;
    }
    if (!folder) return;
    const got = await call(commands.engineOutline(folder, engine.unsaved));
    if (seq !== this.#seq) return;
    // A file in the middle of being typed can't be read: what it held stays listed meanwhile.
    const old = (this.data?.things ?? []).filter((x) => got.unread.includes(x.file));
    this.data = old.length > 0 ? { ...got, things: [...got.things, ...old] } : got;
    this.rev++;
    // The row of last time wants the game's names and values too.
    if (this.picked) void this.readGame(this.picked.slice(0, this.picked.indexOf(":")) as ThingKind);
  }

  /** Adds to the mod with `run`, then marks the rows that are new and picks the first of the kind asked for. */
  async watch(run: () => Promise<boolean>, of: ThingKind | null = null): Promise<boolean> {
    const before = new Set([...this.mine.values()].flat().map((r) => r.key));
    if (!(await run())) return false;
    await this.read();
    const added = [...this.mine.values()].flat().filter((r) => !before.has(r.key));
    this.fresh = new Set(added.map((r) => r.key));
    const first = added.find((r) => r.group === of) ?? added.find((r) => r.things.some((x) => x.key.length > 0) && r.group !== "option") ?? added.find((r) => r.group === "code") ?? added[0];
    if (first) this.pick(first);
    return true;
  }

  /** Reads the game's things of a group, once. */
  async readGame(group: ThingKind): Promise<void> {
    const kinds = [...gameKindsOf(group), ...(GAME_KIND[group] ? [GAME_KIND[group]] : [])];
    const read = async (k: ThingKind) => {
      try {
        const got = await call(commands.engineGameThings(k));
        this.game = { ...this.game, [k]: got };
      } catch {
        this.#asked.delete(k);
      }
    };
    for (const k of kinds) if (!this.#asked.has(k)) this.#asked.set(k, read(k));
    await Promise.all(kinds.map((k) => this.#asked.get(k)));
  }

  /** The game's files are read a while after the start, and again when its folder changes. */
  handle(e: QmEvent): void {
    if (e.type !== "invalidated" || e.scope !== "settings") return;
    const kinds = [...this.#asked.keys()];
    this.#asked.clear();
    for (const k of kinds) void this.readGame(k);
  }

  /** A mod opened as it was left: what is picked, in the view that was in front. */
  async again(): Promise<void> {
    const r = this.row;
    if (!r) return;
    const at = r.things.find((x) => x.file === engine.active && x.line > 0);
    if (engine.view === "files") {
      if (at) engine.jumpTo(at.file, at.line, null, false);
    } else if (engine.view === "sprites" ? pictureOf(r) : toolOf(r) === engine.view) await (engine.view === "sprites" ? engine.openSprite(pictureOf(r) ?? "") : this.view(r));
  }

  /** Picks a row and shows it: in the tool that draws it, else at its lines. */
  async show(r: Row): Promise<void> {
    this.pick(r);
    // With the table in front it goes there, to the row or to the kind.
    if (engine.view === "table" && TABLE_KINDS.includes(r.group) && (r.things.length === 0 || isTable(r))) layout.table = r.group;
    else if (toolOf(r)) await this.view(r);
    else if (r.things.length > 0) await this.lines(r);
    // These have no Inspector beside them: what is picked would be out of sight.
    else if (["studio", "maps", "release"].includes(engine.view)) engine.view = "files";
  }

  pick(r: Row): void {
    this.picked = r.key;
    this.unfold = null;
    void this.readGame(r.group);
  }

  /** The tool that draws the row, with the row in it. */
  async view(r: Row): Promise<void> {
    const tool = toolOf(r);
    const folder = engine.folder;
    if (!tool || !folder) return;
    const thing = r.things[0];
    if (tool === "sprites") {
      const picture = pictureOf(r);
      if (picture) engine.openSprite(picture);
      return;
    }
    engine.show(tool);
    if (tool === "vehicles") {
      const variant = r.things.find((x) => x.kind === "vehicle_variant");
      vehicleEdits.request = { tag: variant?.of ?? r.replaces ?? r.id, variant: variant?.id ?? "" };
    } else if (tool === "maps") mapEdits.request = r.id;
    else if (tool === "structures") structures.request = r.id;
    else if (tool === "studio" && thing?.patch) {
      // The Studio reads what is on disk; the Outline knows the text as it is typed.
      const at = thing.patch;
      await studio.load(folder);
      const there = (studio.patches?.patches ?? []).filter((x) => x.at.file === at.file && (!r.id || x.draft.id === r.id));
      const p = there.find((x) => sameRef(x.at, at)) ?? (r.id && there.length === 1 ? there[0] : undefined);
      if (!p) await this.lines(r);
      else if (p.editable && JSON.stringify(studio.editing) !== JSON.stringify(p.at)) {
        if (!studio.dirty || (await engine.confirmLeave())) await studio.edit(p);
      }
      else if (!p.editable) await this.lines(r);
    }
  }

  async lines(r: Row): Promise<void> {
    const at = linesOf(r);
    if (at) {
      await engine.open(at.file);
      // The keys stay in the list, to go on to the next row.
      engine.jumpTo(at.file, at.line, null, false);
    } else if (r.things[0]) {
      const f = r.things[0].file;
      if (/\.(png|jpe?g|bmp)$/i.test(f)) engine.openSprite(f);
      else if (!/\.(ogg|wav|mp3|flac|ttf|otf)$/i.test(f)) await engine.open(f);
    }
  }

  /** Takes things out of the mod: their tables, or their files. One step to take back. */
  async takeOut(rows: Row[]): Promise<void> {
    for (const r of rows.filter(isFile)) await engine.remove(r.things[0].file);
    const places = rows.filter((r) => !isFile(r)).flatMap((r) => r.things.filter((x) => x.key.length > 0 && x.file.endsWith(".toml")));
    // From the last entry of a list to the first, so the places of the others hold.
    places.sort((a, b) => b.line - a.line || (Number(b.key.at(-1)) - Number(a.key.at(-1)) || 0));
    const files = [...new Set(places.map((x) => x.file))];
    await engine.change(files.map((path) => ({ path, changes: async () => places.filter((x) => x.file === path).map((x) => ({ thing: x.key, edits: [{ key: [], value: null }] })) })));
  }

  parts(r: Row): Part[] {
    return this.data ? partsOf(r, { outline: this.data, game: this.game }) : [];
  }

  /** Copies what a thing sets, or all of the game's numbers of one the mod leaves alone. */
  async copyValues(r: Row): Promise<void> {
    await this.readGame(r.group);
    const parts = await Promise.all(
      this.parts(r).map(async (p) => {
        const { numbers } = split(p.fields);
        if (r.things.length === 0) return { table: p.table, edits: numbers.flatMap((n) => numberEdits(n, plain(p.game[`stats.${n.key}`]?.value ?? p.game[n.key]?.value)) ?? []).filter((e) => e.value !== null) };
        const text = p.at ? await engine.peek(p.file) : null;
        const own = text === null || !p.at ? null : ((await call(commands.engineFieldValues(text, p.at))) as Json);
        if (!isObj(own)) return { table: p.table, edits: [] };
        const doc: Obj = own;
        const ways = numbers.length > 0 ? ["stats", "scale", "add"] : [];
        return {
          table: p.table,
          edits: [
            ...numbers.flatMap((n) => {
              const s = numberText(doc, n.key);
              return s === "" ? [] : s === null ? [{ key: ["stats", n.key], value: getAt(doc, ["stats", n.key]) ?? null }] : (numberEdits(n, s) ?? []);
            }),
            // Its name and what it is stay its own.
            ...Object.entries(doc).flatMap(([key, value]) => (OWN.has(key) || ways.includes(key) ? [] : [{ key: [key], value: value ?? null }])),
          ],
        };
      }),
    );
    this.copied = { of: r.label, group: r.group, parts: parts.filter((p) => p.edits.length > 0) };
  }

  /** Whether values are copied that fit a thing. */
  fits = (r: Row): boolean => this.copied?.group === r.group && this.copied.parts.length > 0;

  /** Writes the copied values into things of the same kind; what those set besides stays. */
  async pasteValues(rows: Row[]): Promise<void> {
    const from = this.copied;
    if (!from) return;
    await Promise.all([...new Set(rows.map((r) => r.group))].map((g) => this.readGame(g)));
    const wanted = rows.flatMap((r) =>
      this.parts(r).filter((p) => !p.taken).flatMap((part) => {
        const edits = from.parts.find((p) => p.table === part.table)?.edits.filter((e) => part.fields.some((f) => f.key === e.key[0]));
        return edits?.length ? [{ part, edits }] : [];
      }),
    );
    await this.write(wanted);
  }

  /** Changes many things at once: one step to take back. */
  async write(wanted: { part: Part; edits: FieldEdit[] }[]): Promise<void> {
    const files = [...new Set(wanted.map((w) => w.part.file))];
    await engine.change(files.map((path) => ({ path, changes: async (text) => changesIn((await call(commands.engineFieldValues(text, []))) as Json, wanted.filter((w) => w.part.file === path)) })));
  }

  /** The rows a file holds or that use it. */
  inFile(path: string): Row[] {
    return [...this.mine.values()].flat().filter((r) => r.things.some((x) => x.file === path || x.files.includes(path)));
  }

  /** Every row of the mod under an id, for what another one names. */
  find(kind: ThingKind, id: string, side?: string | null): Row | null {
    const all = (this.mine.get(groupOf(kind)) ?? []).filter((r) => r.id === id);
    return all.find((r) => side && r.side === side) ?? all.find((r) => !side || !r.side) ?? null;
  }

  /** The game's things by kind and id, as far as they are read. */
  readonly #games = $derived(new Map(GROUPS.map((g) => [g[0], new Map(gameRows(g[0], this.game, [], ofSide).map((r) => [r.id, r]))])));

  /** What a key can name of a kind: each id once, the mod's new things first. */
  everyOne(kind: ThingKind): Map<string, Row> {
    const mine = (this.mine.get(groupOf(kind)) ?? []).filter((r) => r.id && !r.replaces).map((r) => [r.id, r] as const);
    return new Map([...mine, ...(this.#games.get(groupOf(kind)) ?? [])]);
  }

  /** A thing of the mod's, else of the game's. */
  any(kind: ThingKind, id: string): Row | null {
    return this.find(kind, id) ?? this.#games.get(groupOf(kind))?.get(id) ?? null;
  }
}

/** Keys that say which thing it is. */
const OWN = new Set(["id", "tag", "name", "reskin", "replaces", "based_on", "of", "slot"]);

/** One of the game's numbers as it is typed. */
const plain = (v: unknown): string => (Array.isArray(v) ? v.join(" - ") : v === null || v === undefined || typeof v === "object" ? "" : String(v));

/** A thing without an id or a name goes by its kind, and its number among its like. */
function nameless(x: EngineThing): string {
  const n = [...x.key].reverse().find((k) => typeof k === "number");
  if (x.key.length === 0) return x.file;
  const last = x.key.at(-1);
  // [text] and [strings] are both texts; [faction.ranks] is there once.
  if (x.kind === "text") return words(String(last));
  return n === undefined || (n === 0 && last !== 0) ? kindLabel(x.kind) : t("modengine.outline.numbered", { kind: kindLabel(x.kind), n: Number(n) + 1 });
}

const sideName = (side: string): string => (side === "axis" ? t("modengine.outline.side_axis") : t("modengine.outline.side_allied"));
/** The plain soldiers of each side go by one name: the side goes with it. */
const ofSide = (name: string, side: string): string => t("modengine.outline.of_side", { name, side: sideName(side) });

export const outline = new OutlineStore();

/** What is said beside a thing's name: what it stands in for, belongs to or starts from. */
export function detailOf(r: Row): string {
  const x = r.things[0];
  if (r.group === "text" && !x) return String(r.game?.values[""]?.value ?? "");
  if (!x) return r.game?.side && !r.side ? sideName(r.game.side) : "";
  if (r.side === null) return t("modengine.outline.both_sides");
  if (x.by_code) return t("modengine.outline.by_code", { file: x.file });
  if (x.kind === "vehicle_variant") return t("modengine.outline.variant_of", { name: words(x.of ?? "") });
  if (r.group === "patch") return x.of ?? "";
  if (r.replaces) return r.side || r.label === (r.game?.name || words(r.replaces)) ? "" : t("modengine.outline.in_place_of", { name: r.game?.name ?? words(r.replaces) });
  if (r.group === "option") return x.of ?? "";
  if (x.key.length === 0 && r.group !== "mod") return x.count ? String(x.count) : x.file.split("/").slice(0, -1).join("/");
  if (r.group === "mod") return "";
  return x.of ? t("modengine.outline.from", { name: words(x.of) }) : "";
}
