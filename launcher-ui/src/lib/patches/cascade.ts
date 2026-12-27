import type { PatchDetail } from "../bindings";

export type FetchDetail = (id: string) => Promise<PatchDetail | undefined>;

/** Breadth-first from `rootIds` along `next`, keeping the patches `wanted` accepts. */
async function walk(
  rootIds: string[],
  fetch: FetchDetail,
  next: (d: PatchDetail) => string[],
  wanted: (d: PatchDetail) => boolean,
): Promise<PatchDetail[]> {
  const queue = (await Promise.all(rootIds.map((id) => fetch(id).catch(() => undefined)))).filter((d) => d !== undefined);
  const seen = new Set([...rootIds, ...queue.map((d) => d.patch_id)]);
  const out: PatchDetail[] = [];
  for (let d = queue.shift(); d; d = queue.shift()) {
    for (const id of next(d)) {
      if (seen.has(id)) continue;
      seen.add(id);
      const n = await fetch(id).catch(() => undefined);
      if (!n || (n.patch_id !== id && seen.has(n.patch_id))) continue;
      seen.add(n.patch_id);
      if (wanted(n)) out.push(n);
      queue.push(n);
    }
  }
  return out;
}

/** Every enabled patch that needs one of `rootIds`, directly or through another patch, nearest first. */
export function dependentsToDisable(rootIds: string[], fetch: FetchDetail): Promise<PatchDetail[]> {
  return walk(rootIds, fetch, (d) => d.required_by, (d) => !d.disabled);
}

/** Every disabled patch one of `rootIds` needs, directly or through another patch, nearest first. */
export function requirementsToEnable(rootIds: string[], fetch: FetchDetail): Promise<PatchDetail[]> {
  return walk(rootIds, fetch, (d) => d.requires, (d) => d.disabled);
}
