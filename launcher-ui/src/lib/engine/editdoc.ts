import { getContext, setContext } from "svelte";
import type { Json, Obj, Path } from "./mapedit";

/** What the schema's form controls change: a table as JSON, wherever it is kept. The Maps view's
 * map type is one, a part of the inspector's another. */
export interface EditDoc {
  readonly doc: Obj;
  set(path: Path, value: Json | undefined): void;
  /** Takes a key out, and tables it leaves empty down to `keep` steps deep. */
  unset(path: Path, keep: number): void;
  /** The map's size, for keys measured on it; 0 where there is no map. */
  readonly length: number;
  readonly height: number;
  heightLocked: boolean;
}

const KEY = Symbol("edit-doc");
export const setEditDoc = (d: EditDoc): EditDoc => setContext(KEY, d);
/** The table the controls around change, else `other` (the map type). */
export const editDoc = (other: EditDoc): EditDoc => getContext<EditDoc | undefined>(KEY) ?? other;
