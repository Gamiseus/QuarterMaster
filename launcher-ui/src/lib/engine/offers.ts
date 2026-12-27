/** What a key's field offers: the mod's things and the game's of the kind it names, or the mod's files. */
import type { ComboItem } from "../../components/ui";
import { engine } from "../stores/engine.svelte";
import { outline } from "../stores/outline.svelte";
import { filesFor, namedKind } from "./inspect";
import { soundKey } from "./keys";
import type { Field } from "./mapedit";
import { words } from "./things";

export function offersFor(f: Field, table: string): ComboItem[] {
  const kind = namedKind(f, table);
  if (kind) {
    const mine = (outline.mine.get(kind) ?? []).filter((r) => r.id).map((r) => ({ value: r.id, label: r.label }));
    const game = outline.game[kind === "soldier" ? "soldier_numbers" : kind]?.things ?? [];
    // One entry for each name: some are there for both sides.
    const all = [...new Map([...game.map((g) => ({ value: g.id, label: g.name ?? words(g.id) })), ...mine].map((x) => [x.value, x])).values()];
    return f.options?.length ? all.filter((x) => f.options?.includes(x.value)) : all;
  }
  const files = f.kind === "string" ? filesFor(f) : null;
  const own = files ? engine.tree.filter((e) => !e.folder && files.test(e.path)).map((e) => ({ value: e.path, label: "" })) : [];
  // A sound is a file of the mod or one of the game's by its name.
  return soundKey(f) ? [...own, ...(outline.game.sound?.things ?? []).map((g) => ({ value: g.id, label: "" }))] : own;
}

/** Reads the game's things of the kind a key names. */
export function readOffers(f: Field, table: string): void {
  const kind = namedKind(f, table);
  if (kind) void outline.readGame(kind);
  else if (soundKey(f)) void outline.readGame("sound");
}
