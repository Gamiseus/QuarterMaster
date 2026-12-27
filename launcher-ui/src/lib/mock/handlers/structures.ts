import type { SpriteRef, StructureOpened, StructureProfile, StructureSaveRequest, StructureSaved, StructureZone, StructuresList } from "../../bindings";
import { standable } from "../../engine/structures";
import { settings } from "../fixtures";
import { fail, type Handlers } from "../state";
import { mockFileText, mockWorkspace, mockWriteFile } from "./engine";
import { STRUCTURE_GLOBALS, addFeature, gameItem } from "./sprites";

/** The mock's game floors under its buildings, from the building's middle. */
const FLOORS: Record<string, StructureOpened["floors"]> = {
  church: [
    { name: "wood", x: -283, y: -110, width: 700, length: 276, radius: 0, cover: 50 },
    { name: "wood", x: -300, y: 33, width: 0, length: 0, radius: 150, cover: 50 },
  ],
  smallHouse: [{ name: "wood", x: -120, y: -100, width: 240, length: 200, radius: 0, cover: 50 }],
};

/** Each workspace mod's profiles, as its structures.toml holds them. */
const saved = new Map<string, Map<string, StructureProfile>>();

function profilesOf(folder: string): Map<string, StructureProfile> {
  if (!mockWorkspace().has(folder)) fail("not_found", `No mod folder '${folder}'.`);
  // A structures.toml deleted in the Files view takes its profiles with it.
  if (mockFileText(folder, "structures.toml") === undefined) saved.delete(folder);
  let m = saved.get(folder);
  if (!m) {
    m = new Map();
    saved.set(folder, m);
  }
  return m;
}

const clone = <T>(v: T): T => JSON.parse(JSON.stringify(v)) as T;
const n = (v: number) => String(Math.round(v * 100) / 100);
const pt = (p: number[]) => `[${n(p[0])}, ${n(p[1])}]`;
const quoted = (k: string) => (/^[A-Za-z0-9_-]+$/.test(k) ? k : `"${k}"`);

function zoneText(key: string, z: StructureZone): string {
  const l = [`[[${quoted(key)}.zones]]`];
  if (z.name) l.push(`name = "${z.name}"`);
  if (z.kind) l.push(`kind = "${z.kind}"`);
  if (z.shape === "line") l.push(`line = [${pt(z.points[0])}, ${pt(z.points[1])}]`);
  if (z.shape === "box") {
    const [a, b] = z.points;
    l.push(`box = [${n(Math.min(a[0], b[0]))}, ${n(Math.min(a[1], b[1]))}, ${n(Math.max(a[0], b[0]))}, ${n(Math.max(a[1], b[1]))}]`);
  }
  if (z.shape === "circle") l.push(`circle = [${n(z.points[0][0])}, ${n(z.points[0][1])}, ${n(z.radius ?? 0)}]`);
  if (z.shape === "poly") l.push(`poly = [${z.points.map(pt).join(", ")}]`);
  if (z.thickness !== null && z.shape === "line") l.push(`thickness = ${n(z.thickness)}`);
  if (z.sight !== null) l.push(`sight = ${z.sight}`);
  if (z.move !== null) l.push(`move = ${z.move}`);
  if (z.cover !== null) l.push(`cover = ${n(z.cover)}`);
  if (z.facing) l.push(`facing = "${z.facing}"`);
  if (z.resist !== null) l.push(`resist = ${n(z.resist)}`);
  if (z.when.length === 1) l.push(`when = "${z.when[0]}"`);
  else if (z.when.length > 1) l.push(`when = [${z.when.map((w) => `"${w}"`).join(", ")}]`);
  return l.join("\n");
}

function profileText(p: StructureProfile): string {
  const parts: string[] = [];
  const fs = p.floor_standing;
  const ff = p.floor_fortified;
  if (fs !== null || ff !== null || p.zones.length === 0) {
    const head = [`[${quoted(p.key)}]`];
    if (fs !== null && ff === null) head.push(`floor_cover = ${n(fs)}`);
    else if (fs !== null || ff !== null) head.push(`floor_cover = { ${[fs !== null ? `standing = ${n(fs)}` : "", ff !== null ? `fortified = ${n(ff)}` : ""].filter(Boolean).join(", ")} }`);
    parts.push(head.join("\n"));
  }
  for (const z of p.zones) parts.push(zoneText(p.key, z));
  return parts.join("\n\n");
}

function writeFile(folder: string, m: Map<string, StructureProfile>) {
  const text = [...m.values()].map(profileText).join("\n\n");
  mockWriteFile(folder, "structures.toml", text ? `${text}\n` : "");
}

function opened(folder: string, key: string): StructureOpened {
  const k = key.trim();
  if (!k) fail("invalid_input", "A structure needs the name of the image it is for.");
  const game = (g: string) => (STRUCTURE_GLOBALS[g] && settings.game_exe_path ? gameItem(STRUCTURE_GLOBALS[g]) : null);
  const p = profilesOf(folder).get(k);
  const out: StructureOpened = {
    hash: "",
    key: k,
    what: "game_image",
    image: null,
    width: 0,
    height: 0,
    fortified_image: null,
    fortified_width: 0,
    fortified_height: 0,
    destroyed_image: null,
    destroyed_width: 0,
    destroyed_height: 0,
    destroyed_key: null,
    floors: [],
    profile: p ? clone(p) : { key: k, floor_standing: null, floor_fortified: null, zones: [] },
    saved: !!p,
    problem: null,
    note: null,
  };
  const floor = game(`${k}_floor`);
  if (/\.(png|jpe?g|bmp)$/i.test(k) && !k.includes(":")) {
    out.what = "mod_file";
    const text = mockFileText(folder, k);
    if (text === undefined) out.note = `This mod has no file ${k}.`;
    else {
      const m = /(\d+)x(\d+)/.exec(text);
      out.image = { source: "workspace", owner: folder, path: k };
      out.width = m ? Number(m[1]) : 32;
      out.height = m ? Number(m[2]) : 32;
      out.note = "Shown at the file's own size: the zones are in its pixels, centred on it, as the game draws it at size 10.";
    }
  } else if (floor) {
    out.what = "building";
    out.image = floor.sprite;
    out.width = floor.width;
    out.height = floor.height;
    const fort = game(`fortified_${k}_floor`);
    if (fort) {
      out.fortified_image = fort.sprite;
      out.fortified_width = fort.width;
      out.fortified_height = fort.height;
    }
    const wreck = game(`${k}_destroyed`);
    if (wreck) {
      out.destroyed_image = wreck.sprite;
      out.destroyed_width = wreck.width;
      out.destroyed_height = wreck.height;
      out.destroyed_key = `${k}_destroyed`;
    }
    out.floors = FLOORS[k] ?? [];
  } else if (game(k)) {
    const g = game(k);
    out.image = g?.sprite ?? null;
    out.width = g?.width ?? 0;
    out.height = g?.height ?? 0;
  } else {
    out.note = settings.game_exe_path ? `The game has no image or building '${k}'. Another mod may add it.` : "The game's files are not read yet, so its picture cannot be shown. Set the game in Settings, Paths.";
  }
  return out;
}

function save(folder: string, req: StructureSaveRequest): StructureSaved {
  const m = profilesOf(folder);
  const key = req.key.trim();
  if (!key) fail("invalid_input", "A structure needs the name of the image it is for.");
  if (!req.profile) {
    m.delete(key);
    writeFile(folder, m);
    return { hash: "", written: "", message: `Took [${key}] out of structures.toml.`, warnings: [], feature_added: null, profile: null };
  }
  for (const [i, z] of req.profile.zones.entries()) {
    for (const v of [z.cover, z.resist]) if (v !== null && (v < 0 || v > 100)) fail("invalid_input", `The profile was not saved: structures.toml.${key}.zones[${i}]: cover: a value from 0 to 100`);
    if (!standable(z) && ((z.cover ?? 0) > 0 || (z.resist ?? 0) > 0)) fail("invalid_input", `The profile was not saved: structures.toml.${key}.zones[${i}]: soldiers can't stand in a zone that blocks movement, so it can't give cover or resist; put them on a cover zone beside it, where a soldier stands`);
  }
  const p: StructureProfile = { ...clone(req.profile), key, zones: req.profile.zones.map((z, i) => ({ ...clone(z), origin: i })) };
  m.set(key, p);
  writeFile(folder, m);
  const added = addFeature(folder, "structures");
  let message = `Saved [${key}] to structures.toml: ${p.zones.length} zone${p.zones.length === 1 ? "" : "s"}.`;
  if (added) message += ' Added "structures" to mod.json, so a QuarterMaster too old to read the profiles skips the mod.';
  return { hash: "", written: profileText(p), message, warnings: [], feature_added: added ? "structures" : null, profile: clone(p) };
}

export const handlers: Handlers = {
  engine_structures: (args): StructuresList => {
    const folder = String(args.folder);
    const m = profilesOf(folder);
    return {
      exists: mockFileText(folder, "structures.toml") !== undefined,
      entries: [...m.values()].map((p) => ({ key: p.key, zones: p.zones.length, problem: null })),
      buildings: settings.game_exe_path ? ["church", "smallHouse"] : [],
      problem: null,
    };
  },
  engine_structure_key: (args): string => {
    const r = args.sprite as SpriteRef;
    if (r.source === "game") {
      const g = Object.entries(STRUCTURE_GLOBALS).find(([, path]) => path === r.path)?.[0] ?? (r.path.split("/").pop() ?? r.path).replace(/\.[^.]+$/, "");
      return g.endsWith("_floor") ? g.slice(0, -"_floor".length) : g;
    }
    if (r.source === "workspace" && r.owner === String(args.folder)) return r.path;
    return `${r.owner}:${r.path}`;
  },
  engine_structure_open: (args) => opened(String(args.folder), String(args.key)),
  engine_structure_save: (args) => save(String(args.folder), args.req as StructureSaveRequest),
};
