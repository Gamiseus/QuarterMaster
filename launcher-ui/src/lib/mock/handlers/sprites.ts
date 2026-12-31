import type { OverlayDef, RunCarry, TurretDef, TurretRun, TurretRunFrame, TurretRunRequest, VehicleChoice, VehicleEdits, VehicleOverlay, VehicleSaved, VehiclePart, VehicleTurret, VehicleView, CraterInfo, CraterSaveRequest, CraterSaved, DebrisInfo, DebrisSaveRequest, DebrisSaved, WreckInfo, WreckSaveRequest, WreckSaved, SpriteCatalog, SpriteItem, SpritePlace, SpriteRef, SpriteSaveRequest, SpriteSaved, SpriteShelf, SpriteUse, SpriteUses } from "../../bindings";
import { deg, poseTurrets, rad } from "../../engine/vehicle";
import { mods, settings } from "../fixtures";
import { fail, type Handlers } from "../state";
import { mockFileText, mockWorkspace, mockWriteFile } from "./engine";

/** The game's images in the mock: path and pixel size. */
const GAME: [string, number, number][] = [
  ["sprites/allied_fire.png", 60, 30],
  ["sprites/allied_aim.png", 60, 30],
  ["sprites/allied_walk1.png", 60, 30],
  ["sprites/allied_walk2.png", 60, 30],
  ["sprites/allied_walk3.png", 60, 30],
  ["sprites/top_m1.png", 40, 12],
  ["sprites/side_m1.png", 50, 20],
  ["sprites/rank_1.png", 18, 22],
];

/** The game's vehicle images the wreck maker reads (not in the image lists). */
const VEHICLE_IMAGES: [string, number, number][] = [
  ["sprites/crater.png", 201, 192],
  ["sprites/deepCrater.png", 700, 600],
  ["sprites/shermanBody.png", 250, 250],
  ["sprites/shermanTurret.png", 250, 250],
  ["sprites/sherman_husk.png", 210, 410],
  ["sprites/greyHound_husk.png", 90, 160],
  ["sprites/churchill_husk.png", 80, 150],
  ["sprites/churchillBody.png", 70, 140],
];

/** The game's building and map object pictures the Structures view reads (not in the lists). */
const STRUCTURE_IMAGES: [string, number, number][] = [
  ["sprites/church_floor.png", 720, 300],
  ["sprites/fortified_church.png", 720, 300],
  ["sprites/church_destroyed.png", 700, 280],
  ["sprites/smallHouse_floor.png", 260, 220],
  ["sprites/sandBags.png", 40, 40],
];

/** The globals of the mock's structure pictures. */
export const STRUCTURE_GLOBALS: Record<string, string> = {
  church_floor: "sprites/church_floor.png",
  fortified_church_floor: "sprites/fortified_church.png",
  church_destroyed: "sprites/church_destroyed.png",
  smallHouse_floor: "sprites/smallHouse_floor.png",
  sandBags: "sprites/sandBags.png",
};

const stemOf = (path: string) => (path.split("/").pop() ?? path).replace(/\.[^.]+$/, "");
const isImage = (path: string) => /\.(png|jpe?g|bmp)$/i.test(path);

function hue(text: string): number {
  let h = 0;
  for (let i = 0; i < text.length; i++) h = (h * 31 + text.charCodeAt(i)) % 360;
  return h;
}

/** A stand-in picture: a body and a head, so a misplaced one shows. */
export function picture(key: string, w: number, h: number): string {
  const c = hue(key);
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">` +
    `<rect x="${w * 0.2}" y="${h * 0.35}" width="${w * 0.6}" height="${h * 0.55}" fill="hsl(${c} 45% 45%)"/>` +
    `<circle cx="${w * 0.35}" cy="${h * 0.25}" r="${Math.min(w, h) * 0.18}" fill="hsl(${(c + 40) % 360} 50% 70%)"/>` +
    `<rect x="${w * 0.55}" y="${h * 0.45}" width="${w * 0.42}" height="${Math.max(1, h * 0.08)}" fill="#222"/>` +
    `</svg>`;
  return `data:image/svg+xml;base64,${btoa(svg)}`;
}

/** The pictures of the mock's map preview (not in the game's catalogue, so the Sprites view
 * keeps its list). */
export const MAP_IMAGES: [string, number, number][] = [
  ["sprites/bg.png", 1282, 720],
  ["sprites/bg1.png", 300, 300],
  ["sprites/smallHouse_roof.png", 260, 180],
  ["sprites/tree1.png", 120, 120],
  ["sprites/crate.png", 40, 40],
  ["sprites/road.png", 140, 720],
];

export function gameItem(path: string): SpriteItem | null {
  const g =
    GAME.find(([p]) => p === path) ??
    VEHICLE_IMAGES.find(([p]) => p === path) ??
    STRUCTURE_IMAGES.find(([p]) => p === path) ??
    MAP_IMAGES.find(([p]) => p === path);
  return g ? { sprite: { source: "game", owner: "", path }, name: stemOf(path), width: g[1], height: g[2] } : null;
}

/** A mod image's size, from its stand-in text "PNG 64x40". */
function modSize(text: string | undefined | null): [number, number] {
  const m = /(\d+)x(\d+)/.exec(text ?? "");
  return m ? [Number(m[1]), Number(m[2])] : [32, 32];
}

function folderOf(source: SpriteRef["source"], owner: string): Map<string, string | null> {
  if (source === "workspace") return mockWorkspace().get(owner) ?? fail("not_found", `No mod folder '${owner}'.`);
  if (source === "library") {
    if (!mods.some((m) => m.id === owner)) fail("not_found", `No library mod '${owner}'.`);
    return new Map([[`sprites/${owner}_badge.png`, "PNG 24x24"]]);
  }
  return fail("invalid_input", "The game is not a folder.");
}

function catalog(source: SpriteRef["source"], owner: string): SpriteCatalog {
  if (source === "game") {
    if (!settings.game_exe_path) fail("not_found", "The game's files are not read yet.");
    return { items: GAME.map(([p]) => gameItem(p) as SpriteItem), truncated: false };
  }
  const f = folderOf(source, owner);
  const items: SpriteItem[] = [];
  for (const [path, text] of f) {
    if (text === null || !isImage(path)) continue;
    const [w, h] = modSize(text);
    items.push({ sprite: { source, owner, path }, name: stemOf(path), width: w, height: h });
  }
  items.sort((a, b) => a.sprite.path.toLowerCase().localeCompare(b.sprite.path.toLowerCase()));
  return { items, truncated: false };
}

/** A `[sprites.<global>]` table of qm.toml, or the faction's `<global> = { ... }`, as text. */
function ruleText(folder: string, global: string, faction: boolean): string {
  const file = mockFileText(folder, faction ? "faction.toml" : "qm.toml") ?? "";
  if (faction) {
    const line = new RegExp(`^${global} = \\{(.*)\\}\\s*$`, "m").exec(file);
    return line ? line[1].replace(/,\s*/g, "\n") : "";
  }
  const at = file.indexOf(`[sprites.${global}]`);
  if (at < 0) return "";
  const rest = file.slice(at + `[sprites.${global}]`.length);
  const end = rest.search(/^\[/m);
  return end < 0 ? rest : rest.slice(0, end);
}

function nums(text: string, key: string): number[] | null {
  const m = new RegExp(`\\b${key}\\s*=\\s*\\[\\s*(-?[\\d.]+)\\s*,\\s*(-?[\\d.]+)\\s*\\]`).exec(text);
  return m ? [Number(m[1]), Number(m[2])] : null;
}

function use(folder: string, global: string, faction: boolean, original: SpriteItem | null, file: [number, number]): SpriteUse {
  const rule = ruleText(folder, global, faction);
  const size = nums(rule, "size");
  const bw = size ? size[0] : original ? original.width : file[0];
  const bh = size ? size[1] : original ? original.height : file[1];
  const offset = nums(rule, "offset") ?? [0, 0];
  const draw = nums(rule, "draw_size") ?? [bw, bh];
  const rotate = Number(/\brotate\s*=\s*(-?[\d.]+)/.exec(rule)?.[1] ?? 0);
  const flip = /\bflip\s*=\s*"(\w+)"/.exec(rule)?.[1] ?? "";
  const placed = /\b(offset|draw_size|rotate|flip)\b/.test(rule);
  return {
    global,
    target: faction ? "faction" : "qm",
    original,
    box_width: bw,
    box_height: bh,
    place: { x: offset[0], y: offset[1], width: draw[0], height: draw[1], rotate, flip_x: flip.includes("x"), flip_y: flip.includes("y") },
    placed,
    size_rule: size ? `size = [${size[0]}, ${size[1]}]` : null,
  };
}

function uses(folder: string, path: string): SpriteUses {
  const f = folderOf("workspace", folder);
  const text = f.get(path);
  if (text === undefined || text === null) fail("not_found", `No file '${path}' in ${folder}.`);
  const [w, h] = modSize(text);
  const file: SpriteItem = { sprite: { source: "workspace", owner: folder, path }, name: stemOf(path), width: w, height: h };
  const out: SpriteUse[] = [];
  const notes: string[] = [];
  const faction = f.get("faction.toml");
  if (faction) {
    for (const m of faction.matchAll(/(\w+) = "([^"]+)"/g)) {
      if (m[2] !== path) continue;
      const global = `allied_${m[1]}`;
      out.push(use(folder, global, true, gameItem(`sprites/${global}.png`), [w, h]));
    }
  }
  if (path.startsWith("assets/")) {
    const global = stemOf(path);
    const original = gameItem(`sprites/${global}.png`);
    if (!original) notes.push(`The game has no image named ${global}, so this one is added as a new image of that name. Pick an image to compare it with.`);
    out.push(use(folder, global, false, original, [w, h]));
  } else if (out.length === 0) {
    notes.push("The game does not load this file: only images under assets/ and the ones faction.toml names are. Pick an image to compare it with; the place cannot be saved.");
  }
  return { file, uses: out, note: notes.length > 0 ? notes.join(" ") : null };
}

const r2 = (v: number) => Math.round(v * 100) / 100;

function keys(p: SpritePlace, bw: number, bh: number): [string, string][] {
  const out: [string, string][] = [];
  if (r2(p.x) !== 0 || r2(p.y) !== 0) out.push(["offset", `[${r2(p.x)}, ${r2(p.y)}]`]);
  if (Math.abs(r2(p.width) - r2(bw)) > 0.004 || Math.abs(r2(p.height) - r2(bh)) > 0.004) out.push(["draw_size", `[${r2(p.width)}, ${r2(p.height)}]`]);
  let t = r2(p.rotate % 360);
  if (t > 180) t -= 360;
  if (t <= -180) t += 360;
  if (t !== 0) out.push(["rotate", String(t)]);
  const flip = `${p.flip_x ? "x" : ""}${p.flip_y ? "y" : ""}`;
  if (flip) out.push(["flip", `"${flip}"`]);
  return out;
}

export function addFeature(folder: string, feature: string): boolean {
  const text = mockFileText(folder, "mod.json");
  if (!text || text.includes(`"${feature}"`)) return false;
  const next = text.includes('"qm_features"')
    ? text.replace(/"qm_features":\s*\[/, `"qm_features": ["${feature}", `).replace(", ]", "]")
    : text.replace("{", `{\n  "qm_features": ["${feature}"],`);
  mockWriteFile(folder, "mod.json", next);
  return true;
}

function save(folder: string, req: SpriteSaveRequest): SpriteSaved {
  const k = keys(req.place, req.box_width, req.box_height);
  const faction = req.target === "faction";
  const file = faction ? "faction.toml" : "qm.toml";
  let text = mockFileText(folder, file) ?? (faction ? fail("not_found", "The mod has no faction.toml.") : '[manifest]\nversion = "1.0.0"\n');
  let written = "";
  if (faction) {
    const line = new RegExp(`^${req.global} = .*\\n?`, "m");
    text = text.replace(line, "");
    if (k.length > 0) {
      written = `${req.global} = { ${k.map(([a, b]) => `${a} = ${b}`).join(", ")} }`;
      text = text.includes("[sprites]") ? text.replace("[sprites]\n", `[sprites]\n${written}\n`) : `${text.trimEnd()}\n\n[sprites]\n${written}\n`;
      written = `[sprites]\n${written}`;
    }
  } else {
    const head = `[sprites.${req.global}]`;
    const at = text.indexOf(head);
    let kept: string[] = [];
    if (at >= 0) {
      const rest = text.slice(at + head.length);
      const end = rest.search(/^\[/m);
      const body = end < 0 ? rest : rest.slice(0, end);
      kept = body.split("\n").filter((l) => l.trim() && !/^(offset|draw_size|rotate|flip)\b/.test(l.trim()));
      text = text.slice(0, at) + (end < 0 ? "" : rest.slice(end));
    }
    const lines = [...kept, ...k.map(([a, b]) => `${a} = ${b}`)];
    if (lines.length > 0) {
      written = `${head}\n${lines.join("\n")}`;
      text = `${text.trimEnd()}\n\n${written}\n`;
    }
  }
  mockWriteFile(folder, file, text);
  const feature = faction ? "faction_sprite_sizes" : "sprite_transforms";
  const added = k.length > 0 && addFeature(folder, feature);
  const where = faction ? `${file}, [sprites] ${req.global}` : `${file}, [sprites.${req.global}]`;
  let message = k.length === 0 ? `Saved into ${where}: no place, so the game draws your image filling the original's box.` : `Saved into ${where}. In game your image is placed as you lined it up, inside the original's box.`;
  if (added) message += ` Added "${feature}" to mod.json, so a QuarterMaster too old for it skips the mod instead of drawing the image out of place.`;
  return { file, written, message, feature_added: added ? feature : null };
}

export const handlers: Handlers = {
  engine_sprite_shelves: (args): SpriteShelf[] => {
    const folder = String(args.folder);
    const ws = mockWorkspace();
    if (!ws.has(folder)) fail("not_found", `No mod folder '${folder}'.`);
    const name = (f: string) => /"name":\s*"([^"]+)"/.exec(ws.get(f)?.get("mod.json") ?? "")?.[1] ?? f;
    const out: SpriteShelf[] = [{ source: "workspace", owner: folder, label: name(folder) }];
    if (settings.game_exe_path) out.push({ source: "game", owner: "", label: "The game" });
    for (const f of ws.keys()) if (f !== folder) out.push({ source: "workspace", owner: f, label: name(f) });
    for (const m of mods) out.push({ source: "library", owner: m.id, label: `${m.name} ${m.version}` });
    return out;
  },
  engine_sprite_catalog: (args) => catalog(args.source as SpriteRef["source"], String(args.owner)),
  engine_sprite_image: (args) => {
    const r = args.sprite as SpriteRef;
    if (r.source === "game") {
      const g = gameItem(r.path) ?? fail("not_found", `The game has no image ${r.path}.`);
      return picture(`game:${r.path}`, g.width, g.height);
    }
    if (r.path.split("/").some((p) => p === ".." || p === "")) fail("invalid_input", `'${r.path}' is not a path inside the mod.`);
    const f = folderOf(r.source, r.owner);
    const text = f.get(r.path);
    if (text === undefined || text === null) fail("not_found", `No image '${r.path}'.`);
    const [w, h] = modSize(text);
    // The text can change (a new version of the file): the picture follows it.
    return picture(`${r.owner}:${r.path}:${text}`, w, h);
  },
  engine_sprite_uses: (args) => uses(String(args.folder), String(args.path)),
  engine_sprite_save: (args) => save(String(args.folder), args.req as SpriteSaveRequest),
  engine_debris_info: (args) => debrisInfo(String(args.tag)),
  engine_debris_save: (args) => debrisSave(String(args.folder), args.req as DebrisSaveRequest),
  engine_wreck_info: (args) => wreckInfo(String(args.tag)),
  engine_wreck_save: (args) => wreckSave(String(args.folder), args.req as WreckSaveRequest),
  engine_crater_info: () => craterInfo(),
  engine_vehicle_list: (args) => vehicleList(String(args.folder)),
  engine_vehicle_view: (args) => vehicleView(String(args.folder), String(args.tag), (args.variant as string | null) ?? null, (args.edits as VehicleEdits | null) ?? null),
  engine_vehicle_save: (args) => vehicleSave(String(args.folder), String(args.tag), (args.variant as string | null) ?? null, args.edits as VehicleEdits),
  engine_vehicle_turrets_run: (args) => turretsRun(String(args.folder), String(args.tag), args.req as TurretRunRequest),
  engine_crater_save: (args) => craterSave(String(args.folder), args.req as CraterSaveRequest),
};

/** The game's debris in the mock: the Sherman's thirteen and the Panzer IV's first three. */
const DEBRIS: Record<string, [number, number][]> = {
  sherman: [[77, 64], [95, 21], [97, 21], [18, 40], [25, 63], [10, 64], [8, 102], [6, 21], [73, 21], [29, 21], [23, 65], [13, 64], [131, 70]],
  panzer4: [[55, 25], [30, 18], [40, 22]],
};

function debrisInfo(tag: string): DebrisInfo {
  const pieces = DEBRIS[tag];
  const vehicles = Object.keys(DEBRIS);
  if (!pieces) fail("not_found", `The game has no debris for '${tag}'. Vehicles with debris: ${vehicles.join(", ")}.`);
  return { tag, pieces: pieces.map(([width, height]) => ({ width, height })), body: { width: 200, height: 400 }, vehicles, files: `sprites/${tag}_debris` };
}

function debrisSave(folder: string, req: DebrisSaveRequest): DebrisSaved {
  const prefix = req.prefix.trim().replace(/\.png$/, "");
  if (!prefix || prefix.endsWith("/")) fail("invalid_input", "Give the pieces a name: a folder and a file name, such as vehicles/t34/debris.");
  const files = req.pieces.map((_, i) => {
    const path = `${prefix}${i + 1}.png`;
    // The mock keeps a 100x100 stand-in for each piece.
    mockWriteFile(folder, path, "PNG 100x100");
    return path;
  });
  return {
    files,
    message: `Wrote ${files.length} pieces (${prefix}1.png to ${prefix}${files.length}.png). A vehicle reskin or variant in faction.toml takes them with debris = "${prefix}".`,
  };
}

/** The vehicles with a wreck in the mock: their own husk (if the game loads one) and the one left. */
const WRECKS: Record<string, { left: string; husk: string; body?: string; turret?: string }> = {
  sherman: { left: "sherman_husk", husk: "sprites/sherman_husk.png", body: "sprites/shermanBody.png", turret: "sprites/shermanTurret.png" },
  churchill: { left: "sherman_husk", husk: "sprites/churchill_husk.png", body: "sprites/churchillBody.png" },
  greyHound: { left: "greyHound_husk", husk: "sprites/greyHound_husk.png" },
};

/** The game's craters in the mock: the explosion's and the heavy shell's. */
function craterInfo(): CraterInfo {
  const what: Record<string, string> = { crater: "left by explosions outside a roofed building, drawn larger for a bigger blast", deepCrater: "left by the heavy bomber's bombs and the V-1" };
  return { craters: Object.keys(what).map((g) => ({ global: g, what: what[g], item: gameItem(`sprites/${g}.png`) as SpriteItem })) };
}

function craterSave(folder: string, req: CraterSaveRequest): CraterSaved {
  let path = req.path.trim().replace(/\\/g, "/");
  if (!path || path.endsWith("/")) fail("invalid_input", `Give the crater a name: a folder and a file name, such as assets/sprites/${req.global}.png.`);
  if (path.split("/").some((p) => p === "..")) fail("invalid_input", `'${path}' is not a path inside the mod.`);
  if (!/\.png$/i.test(path)) path += ".png";
  if (!req.image.startsWith("data:image/png;base64,")) fail("invalid_input", "The crater is not a PNG image.");
  mockWriteFile(folder, path, "PNG 402x384");
  const replaces = path.toLowerCase() === `assets/sprites/${req.global.toLowerCase()}.png`;
  return {
    file: path,
    message: replaces
      ? `Wrote ${path}. It replaces the game's ${req.global} while the mod is on, shown at the game's size whatever its own.`
      : `Wrote ${path}. To show it in place of the game's ${req.global}, save it as assets/sprites/${req.global}.png, or name it in a faction's [sprites]: ${req.global} = "${path}".`,
  };
}

/** The Vehicles view in the mock: New Uniforms changes the Sherman (the wiki's turrets: a cupola
 * on the turret with its gun and its commander, and a bow gun) and the Puma's turret image. */
function vehicleList(folder: string): VehicleChoice[] {
  mockWorkspace().get(folder) ?? fail("not_found", `No mod folder '${folder}'.`);
  const changed = folder === "NewUniforms";
  return [
    { tag: "sherman", side: "allied", changed },
    { tag: "jeep", side: "allied", changed: false },
    { tag: "puma", side: "axis", changed: false },
  ];
}

/** The mod's turrets and overlays as its qm.toml writes them, by folder and vehicle; a save in
 * the mock changes them here. New Uniforms' Sherman has the wiki's turrets. */
const VEHICLE_DEFS = new Map<string, { turrets: TurretDef[]; overlays: OverlayDef[] }>([
  [
    "NewUniforms:sherman",
    {
      turrets: [
        { id: "cupola", parent: "turret", file: "vehicles/sherman/cupola.png", offset: [15, -20], aims: "target", arc: [-120, 120], range: 700 },
        { id: "cupola_mg", parent: "cupola", file: "vehicles/sherman/cupola_mg.png", pivot: [0, -10], gun: { burst: [4, 8], muzzle: [0, 24], ammo: 200 } },
        { id: "commander", parent: "cupola", file: "vehicles/sherman/commander.png", when: "manned" },
        { id: "bow_mg", offset: [20, 58], aims: "target", arc: [-25, 25], targets: "soldiers", gun: {} },
      ],
      overlays: [],
    },
  ],
]);

/** The turrets settled as the backend settles them: checked (a bad one left out, and said),
 * parents first, each taking its parent's range, targets and layer unless set. */
function settleTurrets(defs: TurretDef[], image: (f: string) => SpriteItem | null, notes: string[], at: string): VehicleTurret[] {
  const up: Record<string, { range: number; targets: string; layer: string }> = {
    body: { range: 600, targets: "any", layer: "above_body" },
    turret: { range: 600, targets: "any", layer: "above_turret" },
  };
  const good = defs.filter((t, i) => {
    if (!/^[A-Za-z0-9_-]+$/.test(t.id)) {
      notes.push(`${at}.turrets[${i}].id: "${t.id}" is letters, digits, _ and - only.`);
      return false;
    }
    if (t.arc && t.arc[0] > t.arc[1]) {
      notes.push(`${at}.turrets[${i}].arc: [from, to] in degrees from where it rests, from no more than to, at most 360 apart.`);
      return false;
    }
    return true;
  });
  const out: VehicleTurret[] = [];
  let pending = good;
  for (;;) {
    const before = pending.length;
    pending = pending.filter((t) => {
      const parent = t.parent ?? "body";
      const p = up[parent];
      if (!p) return true;
      const v: VehicleTurret = {
        id: t.id,
        parent,
        image: t.file ? image(t.file) : null,
        size: t.size ?? null,
        offset: t.offset ?? [0, 0],
        pivot: t.pivot ?? [0, 0],
        facing: t.facing ?? 0,
        aims: t.aims ?? "parent",
        arc: t.arc ?? null,
        turn_rate: t.turn_rate ?? 120,
        range: t.range ?? p.range,
        targets: t.targets ?? p.targets,
        layer: t.layer ?? p.layer,
        when: t.when ?? "always",
        gun: t.gun ? { fires: t.gun.fires ?? null, muzzle: t.gun.muzzle ?? [0, 0], cone: t.gun.cone ?? 10, burst: t.gun.burst ?? null, interval: t.gun.interval ?? null, reload: t.gun.reload ?? null, ammo: t.gun.ammo ?? null, crew: t.gun.crew ?? "gunner", flame: t.gun.flame ?? null } : null,
      };
      up[v.id] = { range: v.range, targets: v.targets, layer: v.layer };
      out.push(v);
      return false;
    });
    if (pending.length === before) break;
  }
  for (const t of pending) notes.push(`${at}.turrets[${defs.indexOf(t)}].parent: "${t.parent}" is not body, turret or one of its turrets' ids; the turret is left out.`);
  return out;
}

function vehicleView(folder: string, tag: string, variant: string | null, edits: VehicleEdits | null = null): VehicleView {
  const files = mockWorkspace().get(folder) ?? fail("not_found", `No mod folder '${folder}'.`);
  if (!["sherman", "jeep", "puma"].includes(tag)) fail("not_found", `'${tag}' is not a game vehicle.`);
  const mine = (path: string): SpriteItem | null => {
    const text = files.get(path);
    if (text === undefined || text === null) return null;
    const [w, h] = modSize(text);
    return { sprite: { source: "workspace", owner: folder, path }, name: stemOf(path), width: w, height: h };
  };
  const part = (name: string, turns: string, when: string): VehiclePart | null => {
    const item = gameItem(`sprites/${tag}${name}.png`);
    if (!item) return null;
    const place = { x: 0, y: 0, width: item.width, height: item.height, rotate: 0, flip_x: false, flip_y: false };
    return { part: name, turns, when, shown: { global: `${tag}${name}`, image: item, from: "game", box_width: item.width, box_height: item.height, place } };
  };
  const parts = [part("Body", "body", "always"), part("Turret", "turret", "always")].filter((p): p is VehiclePart => p !== null);
  const written = VEHICLE_DEFS.get(`${folder}:${tag}`);
  const turretDefs = edits?.turrets ? edits.turrets.map((t) => t.def) : (written?.turrets ?? []);
  const overlayDefs = edits?.overlays ? edits.overlays.map((o) => o.def) : (written?.overlays ?? []);
  const notes: string[] = parts.length === 0 ? [`The game has no image ${tag}Body, and the mod gives none.`] : [];
  const at = `qm.toml [vehicles.${tag}]`;
  const turrets = settleTurrets(turretDefs, mine, notes, at);
  const overlays: VehicleOverlay[] = overlayDefs.map((o) => ({
    image: mine(o.file),
    file: o.file,
    size: o.size ?? null,
    offset: o.offset ?? [0, 0],
    pivot: o.pivot ?? [0, 0],
    follows: o.follows ?? "body",
    layer: o.layer ?? "above_body",
    when: o.when ?? "always",
    spin: o.spin ?? 0,
    range: o.range ?? 600,
  }));
  return {
    tag,
    side: tag === "puma" ? "axis" : "allied",
    variant: variant || null,
    variants: [],
    game_turret: parts.some((p) => p.part === "Turret"),
    parts,
    turrets,
    overlays,
    turrets_from: written?.turrets.length ? at : null,
    overlays_from: written?.overlays.length ? at : null,
    turret_defs: turretDefs,
    overlay_defs: overlayDefs,
    turrets_saves_to: at,
    overlays_saves_to: at,
    muzzle: null,
    notes,
  };
}

function vehicleSave(folder: string, tag: string, variant: string | null, edits: VehicleEdits): VehicleSaved {
  const notes: string[] = [];
  const v = vehicleView(folder, tag, variant, edits);
  const bad = v.notes.filter((n) => n.includes("].id:") || n.includes("].arc:"));
  if (bad.length > 0) fail("invalid_input", `Not saved: ${bad.join(" ")}`);
  const key = `${folder}:${tag}`;
  const now = VEHICLE_DEFS.get(key) ?? { turrets: [], overlays: [] };
  VEHICLE_DEFS.set(key, { turrets: edits.turrets ? edits.turrets.map((t) => t.def) : now.turrets, overlays: edits.overlays ? edits.overlays.map((o) => o.def) : now.overlays });
  const what = [edits.turrets ? "turrets" : null, edits.overlays ? "overlays" : null].filter(Boolean).join(" and the ");
  return { message: `Saved the ${what} to qm.toml [vehicles.${tag}].`, warnings: notes };
}

/** The turrets' run in the mock: straight turns at each turret's rate toward its marker (or the
 * shared one), refused outside range, kind and arc; the game turret at 0.5 radians a second the
 * short way, aiming about 4 degrees counterclockwise of its marker as the game's does. Guns fire
 * every fifth of a second and count their rounds, carried from run to run. The real run steps
 * the game's code. */
function turretsRun(folder: string, tag: string, req: TurretRunRequest): TurretRun {
  const v = vehicleView(folder, tag, req.variant ?? null, req.edits ?? null);
  const step = 1 / 30;
  const wrap = (d: number) => ((((d + 180) % 360) + 360) % 360) - 180;
  const shared = req.markers.findIndex((m) => m.of === null);
  const markerOf = (id: string) => {
    const i = req.markers.findIndex((m) => m.of === id);
    return i >= 0 ? i : shared;
  };
  const turned: Record<string, number> = Object.fromEntries(Object.entries(req.turned).filter((e): e is [string, number] => e[1] !== undefined));
  const carry: RunCarry = structuredClone(req.carry ?? { time: 0, guns: {} });
  let turret = req.turret;
  const frames: TurretRunFrame[] = [];
  const why: Record<string, string> = {};
  const n = Math.max(1, Math.round(Math.min(10, req.seconds) / step));
  for (let f = 0; f < n; f++) {
    carry.time += step;
    const gi = markerOf("turret");
    let sights = false;
    let locked = false;
    if (v.game_turret && gi >= 0 && (req.driver || req.gunner)) {
      const m = req.markers[gi];
      const bearing = deg(Math.atan2(-m.y, -m.x)) + 90 - req.hull;
      const d = wrap(bearing - 4.06 - turret);
      const s = deg(0.5) * step;
      turret = Math.abs(d) <= s ? turret + d : turret + Math.sign(d) * s;
      locked = Math.abs(wrap(bearing - 4.06 - turret)) < 1;
      sights = req.gunner && Math.abs(wrap(bearing - turret)) < (req.vehicles ? 5 : 15);
    }
    const poses = poseTurrets(v.turrets, { body: rad(req.hull), turret: rad(req.hull + turret), turned: Object.fromEntries(Object.entries(turned).map(([k, x]) => [k, rad(x)])) });
    const frame: TurretRunFrame = { turret: wrap(turret), turned: {}, targets: {}, fired: [], ammo: {}, sights, locked };
    for (const t of v.turrets) {
      const p = poses[t.id];
      // As the runtime picks: one that points with its parent takes its parent's target.
      const i = t.aims === "parent" ? (frame.targets[t.parent] ?? markerOf(t.id)) : markerOf(t.id);
      if (!p || (t.aims !== "target" && !t.gun)) continue;
      let code: string | null = i < 0 ? "none" : null;
      let rel = 0;
      if (i >= 0) {
        const m = req.markers[i];
        rel = wrap(deg(Math.atan2(p.y - m.y, p.x - m.x)) + 90 - deg(p.rest));
        if (Math.hypot(m.x - p.x, m.y - p.y) > t.range) code = "range";
        else if (t.targets !== "any" && (t.targets === "vehicles") !== req.vehicles) code = "kind";
        else if (t.aims === "target" ? t.arc !== null && (rel < t.arc[0] || rel > t.arc[1]) : Math.abs(rel) > (t.gun?.cone ?? 0)) code = t.aims === "target" ? "arc" : "cone";
      }
      if (t.aims === "target") {
        const want = code ? 0 : rel;
        const now = turned[t.id] ?? 0;
        const s = t.turn_rate * step;
        turned[t.id] = Math.abs(want - now) <= s ? want : now + Math.sign(want - now) * s;
        frame.turned[t.id] = turned[t.id];
      }
      if (!code) frame.targets[t.id] = i;
      const off = t.aims === "target" ? rel - turned[t.id] : 0;
      const crew = t.gun?.crew ?? "gunner";
      const manned = crew === "none" || (crew !== "driver" && req.gunner) || (crew !== "gunner" && req.driver);
      if (t.gun) {
        const g = (carry.guns[t.id] ??= { left: 0, next: 0, ammo: t.gun.ammo });
        if (!code && manned && Math.abs(off) <= t.gun.cone && carry.time >= g.next && (g.ammo === null || g.ammo > 0)) {
          frame.fired.push(t.id);
          if (g.ammo !== null) g.ammo -= 1;
          g.next = carry.time + 0.2;
        }
        if (g.ammo !== null) frame.ammo[t.id] = g.ammo;
      }
      if (f === n - 1) {
        const words: Record<string, string> = {
          range: `Its target is beyond its range (${t.range}).`,
          kind: `It takes ${t.targets} only.`,
          arc: "Its target is outside its arc.",
          cone: `It points with its parent, and its target is outside its gun's cone (${t.gun?.cone ?? 0} degrees either side).`,
          none: "It holds another target.",
        };
        if (code) why[t.id] = words[code];
        else if (t.gun && !manned) why[t.id] = crew === "any" ? "Its gun holds its fire: nobody is in." : `Its gun holds its fire: the ${crew} is out.`;
      }
    }
    frames.push(frame);
  }
  return { step, frames, why, game_why: null, warnings: [], carry };
}

function wreckInfo(tag: string): WreckInfo {
  const vehicles = Object.keys(WRECKS);
  const w = WRECKS[tag] ?? fail("not_found", `The game leaves no wreck for '${tag}'. Vehicles with a wreck: ${vehicles.join(", ")}.`);
  const item = (p?: string) => (p ? gameItem(p) : null);
  return { tag, husk: item(w.husk) as SpriteItem, left: w.left, body: item(w.body), turret: item(w.turret), vehicles };
}

function wreckSave(folder: string, req: WreckSaveRequest): WreckSaved {
  let path = req.path.trim().replace(/\\/g, "/");
  if (!path || path.endsWith("/")) fail("invalid_input", "Give the wreck a name: a folder and a file name, such as vehicles/t34/wreck.png.");
  if (path.split("/").some((p) => p === "..")) fail("invalid_input", `'${path}' is not a path inside the mod.`);
  if (!/\.png$/i.test(path)) path += ".png";
  if (!req.image.startsWith("data:image/png;base64,")) fail("invalid_input", "The wreck is not a PNG image.");
  mockWriteFile(folder, path, "PNG 100x100");
  return {
    file: path,
    message: `Wrote ${path}. A ${req.tag} reskin or variant in faction.toml takes it with husk = "${path}"; any mod's qm.toml with [vehicles.${req.tag}] wreck = "${path}" (and "vehicle_wrecks" in qm_features).`,
  };
}
