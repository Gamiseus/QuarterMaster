import type { MapDraw, MapGenerator, MapGenerators, MapImage, MapPreview, MapPreviewRequest, MapSketch, MapTypesView } from "../../bindings";
import { fail, type Handlers } from "../state";
import { mockFileText, mockWorkspace, mockWriteFile } from "./engine";
import { gameItem } from "./sprites";

/** A few of the Campaign's sectors: key, name, first and last step. */
const SECTORS: [string, string, number, number][] = [
  ["omaha_beach", "Omaha Beach", 1, 1],
  ["st_lo", "St-Lo", 25, 47],
  ["hurtgen_forest", "Hürtgen Forest", 137, 162],
];

function mapTypeKeys(folder: string): string[] {
  const text = mockFileText(folder, "qm.toml") ?? "";
  return [...text.matchAll(/^\[map_types\.([A-Za-z0-9_]+)\]/gm)].map((m) => m[1]);
}

function generators(folder: string): MapGenerators {
  if (!mockWorkspace().has(folder)) fail("not_found", `No mod folder '${folder}'.`);
  return {
    game: [
      ...SECTORS.map(([key, name, a, b]) => ({ generator: { kind: "sector", name: key }, label: a === b ? `${name} (Campaign, step ${a})` : `${name} (Campaign, steps ${a} to ${b})` })),
      { generator: { kind: "classic", name: "battle" }, label: "Classic battle" },
      { generator: { kind: "event", name: "Halloween" }, label: "Moongrave (special event)" },
    ],
    types: mapTypeKeys(folder).map((k) => ({ generator: { kind: "type", name: `${folder.toLowerCase()}:${k}` }, label: k.replace(/_/g, " ") })),
    why_not: null,
  };
}

/** The mock's map: the backdrop, ground tiles, a road, houses' roofs, trees and crates, placed by
 * the seed (the real one is the game's own code, drawn by its drawState0). */
function preview(req: MapPreviewRequest): MapPreview {
  const g: MapGenerator = req.generator;
  const known = (g.kind === "sector" && SECTORS.some(([k]) => k === g.name)) || (g.kind === "classic" && g.name === "battle") || (g.kind === "event" && g.name === "Halloween") || g.kind === "type";
  if (!known) fail("invalid_input", `'${g.name}' is not a map builder the preview knows.`);
  const paths = ["sprites/bg.png", "sprites/bg1.png", "sprites/smallHouse_roof.png", "sprites/tree1.png", "sprites/crate.png", "sprites/road.png"];
  const images: MapImage[] = paths.map((p, i) => {
    const item = gameItem(p);
    return { id: i + 1, global: p.replace(/^sprites\/|\.png$/g, ""), picture: item, box_width: item?.width ?? 1, box_height: item?.height ?? 1, place: null, from: "game" };
  });
  let s = Math.abs(req.seed) % 2147483646 || 1;
  const rnd = () => (s = (s * 48271) % 2147483647) / 2147483647;
  const at = (id: number, x: number, y: number, r = 0, k = 1, color: [number, number, number, number] = [1, 1, 1, 1]): MapDraw => {
    const i = images[id - 1];
    const c = Math.cos(r);
    const sn = Math.sin(r);
    const ox = i.box_width / 2;
    const oy = i.box_height / 2;
    return { image: id, m: [c * k, sn * k, -sn * k, c * k, x - (c * k * ox - sn * k * oy), y - (sn * k * ox + c * k * oy)], color, add: false, quad: null };
  };
  const draws: MapDraw[] = [];
  for (let x = 150; x < 9000; x += 280) draws.push(at(2, x, 120 + rnd() * 480, rnd() * 6.28));
  draws.push(at(6, 1500 + rnd() * 600, 360));
  const houses = g.name === "hurtgen_forest" ? 0 : 6;
  for (let n = 0; n < houses; n++) {
    const x = 2400 + n * 900 + rnd() * 200;
    const y = 150 + rnd() * 420;
    draws.push(at(3, x + 15, y + 15, 0, 1, [0, 0, 0, 0.3]), at(3, x, y));
  }
  for (let n = 0; n < (g.name === "hurtgen_forest" ? 60 : 20); n++) draws.push(at(4, rnd() * 9000, rnd() * 720, rnd() * 6.28, 0.6 + rnd() * 0.6));
  for (let n = 0; n < 12; n++) draws.push(at(5, rnd() * 9000, rnd() * 720, rnd() * 6.28));
  // Two crates not found yet: drawn only when the hidden are shown.
  if (req.reveal) for (let n = 0; n < 2; n++) draws.push(at(5, 4000 + n * 300, 200));
  return {
    end_line: 9000,
    height: 720,
    images,
    draws,
    shapes: [],
    backdrop: 1,
    night: null,
    counts: [
      { list: "hidden", count: 2 },
      { list: "buildings", count: houses },
      { list: "road", count: 1 },
      { list: "forest", count: g.name === "hurtgen_forest" ? 60 : 20 },
      { list: "placeables", count: 12 },
    ],
    warnings: [],
    errors: [],
    map_type: g.kind === "type" ? g.name : null,
    // A mod's map type: its groups' report and the areas they marked.
    groups:
      g.kind === "type"
        ? [
            { group: `${g.name}:trees`, wanted: 60, placed: 60, short: 0, ms: 12, why: null },
            { group: `${g.name}:trees:undergrowth`, wanted: 90, placed: 86, short: 4, ms: 5, why: "spacing" },
          ]
        : [],
    areas:
      g.kind === "type"
        ? [
            { kind: "water", circle: true, nums: [3000, 300, 60], obstacle: false, margin: 0, index: null },
            { kind: "impassable", circle: false, nums: [5000, 500, 5120, 620], obstacle: true, margin: 10, index: null },
          ]
        : [],
    // A mod's map type: where its groups put their pieces, and one fixed placement.
    pieces:
      g.kind === "type"
        ? [
            { group: `${g.name}:trees`, member: "1", bx: [2000, 300, 2060, 360], fixed: null, entry: null },
            { group: `${g.name}:fixed`, member: "gate", bx: [4000, 340, 4080, 380], fixed: 0, entry: null },
          ]
        : [],
    carried: g.kind === "type" ? [{ key: "garrison", x: 4040, y: 360 }] : [],
    crossings: g.kind === "type" ? [{ x: 1800, y: 360, shape: "cross" }] : [],
    lights: [],
    auras: g.kind === "type" ? [[2030, 330, 120]] : [],
  };
}

/** The mock's map types as the editor holds them, by mod and key (the real ones are qm.toml's). */
const edited = new Map<string, string>();
function mapTypeJson(folder: string, key: string): string {
  const k = `${folder}:${key}`;
  if (!edited.has(k)) edited.set(k, JSON.stringify({ length: 9000, groups: { trees: { members: [{ tree: 3 }], count: 60 } }, fixed: [{ object: "barn", x: 4040, y: 360 }] }));
  return edited.get(k) as string;
}

/** The mock's sketch of a map type: blocks of German buildings with a cobbled street between, a
 * row of houses, and a dirt road, shifted by the seed (the real plan is the backend's). */
function sketch(key: string, name: string, seed: number): MapSketch {
  const shift = Math.abs(seed) % 400;
  const buildings = [
    ...[0, 1, 2, 3].map((i) => ({ object: "germanBuilding", x: 5160 + i * 480, y: 315, w: 320, l: 490, rooftop: i % 2 === 0 })),
    ...[0, 1, 2].map((i) => ({ object: "smallHouse", x: 1830 + shift + i * 360, y: 180, w: 260, l: 180, rooftop: false })),
  ];
  return {
    key,
    name,
    length: 9000,
    background: "bgCologne",
    start: null,
    snow: false,
    roads: [
      { kind: "dirt", x: 1200 + shift, y: 360, length: 720, along: false },
      { kind: "cobble", x: 5475, y: 360, length: 720, along: false },
      { kind: "cobble", x: 5955, y: 360, length: 720, along: false },
      { kind: "cobble", x: 6435, y: 360, length: 720, along: false },
    ],
    buildings,
    lots: [],
    crossings: 0,
    dropped: 0,
    trees: 20,
    rocks: 8,
    hedges: 2,
    objects: 6,
    notes: [],
  };
}

export const handlers: Handlers = {
  engine_map_type_get: (args) => ({ key: String(args.key), json: mapTypeJson(String(args.folder), String(args.key)), in_file: true }),
  engine_map_type_save: (args) => {
    const folder = String(args.folder);
    const key = String(args.key);
    edited.set(`${folder}:${key}`, String(args.json));
    // A new map type: a table of its own in qm.toml, as the backend writes it.
    if (!mapTypeKeys(folder).includes(key)) mockWriteFile(folder, "qm.toml", `${mockFileText(folder, "qm.toml") ?? ""}\n[map_types.${key}]\n`);
    return { message: `Saved the map type ${key}.`, warnings: [] };
  },
  engine_map_type_delete: (args) => {
    const folder = String(args.folder);
    const key = String(args.key);
    const text = mockFileText(folder, "qm.toml") ?? "";
    if (!mapTypeKeys(folder).includes(key)) fail("not_found", `qm.toml has no map type ${key}.`);
    edited.delete(`${folder}:${key}`);
    mockWriteFile(folder, "qm.toml", text.replace(new RegExp(`^\\[map_types\\.${key}\\][^[]*`, "m"), ""));
    return `Took the map type ${key} out of qm.toml.`;
  },
  engine_map_catalogue: () => [
    { name: "barn", kind: "object", list: "buildings", picture: gameItem("sprites/barn_floor.png") },
    { name: "3", kind: "tree", list: "forest", picture: gameItem("sprites/tree3.png") },
    { name: "1", kind: "rock", list: "rocks", picture: null },
  ],
  engine_map_library: () => [],
  engine_map_library_save: (args) => `Saved ${String(args.name)} to your groups.`,
  engine_map_library_take: () => JSON.stringify({ members: [{ tree: 9 }], count: 5 }),
  engine_map_generators: (args): MapGenerators => generators(String(args.folder)),
  engine_map_preview: (args): MapPreview => {
    if (!mockWorkspace().has(String(args.folder))) fail("not_found", `No mod folder '${String(args.folder)}'.`);
    return preview(args.req as MapPreviewRequest);
  },
  engine_map_types: (args): MapTypesView => {
    const folder = String(args.folder);
    const seed = Number(args.seed) || 1;
    if (!mockWorkspace().has(folder)) fail("not_found", `No mod folder '${folder}'.`);
    const keys = mapTypeKeys(folder);
    return { seed, types: keys.map((k) => sketch(k, k.replace(/_/g, " "), seed)), error: null };
  },
};
