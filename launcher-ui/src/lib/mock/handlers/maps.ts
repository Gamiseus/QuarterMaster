import type { MapSketch, MapTypesView } from "../../bindings";
import { fail, type Handlers } from "../state";
import { mockFileText, mockWorkspace } from "./engine";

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
  engine_map_types: (args): MapTypesView => {
    const folder = String(args.folder);
    const seed = Number(args.seed) || 1;
    if (!mockWorkspace().has(folder)) fail("not_found", `No mod folder '${folder}'.`);
    const text = mockFileText(folder, "qm.toml") ?? "";
    const keys = [...text.matchAll(/^\[map_types\.([A-Za-z0-9_]+)\]/gm)].map((m) => m[1]);
    return { seed, types: keys.map((k) => sketch(k, k.replace(/_/g, " "), seed)), error: null };
  },
};
