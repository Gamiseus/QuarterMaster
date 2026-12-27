<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { axisRange, getAt, type Field, type Json, type Obj, type Path, type Pair } from "../../../lib/engine/mapedit";
  import { editDoc } from "../../../lib/engine/editdoc";
  import { mapEdits } from "../../../lib/stores/mapedits.svelte";

  interface Props {
    pair: Pair;
    /** The table the two keys are in. */
    path: Path;
    /** The table's key ("area"), for the map's axes. */
    parent: string;
    /** Names the two controls: "{within} {key}" ("area from"). */
    within: string;
    /** What a reset keeps: see SchemaField. */
    keep: number;
    /** The id of the row's help, which describes both ends. */
    describedby?: string;
    /** The row's label when it isn't the table's ("Along the map"): part of each end's name. */
    row?: string;
  }

  let { pair, path, parent, within, keep, describedby, row = "" }: Props = $props();

  const edits = editDoc(mapEdits);
  /** As in SchemaField: outside the Maps view only where a slider is let go counts. */
  const live = edits === mapEdits;
  let held = $state<{ which: "lo" | "hi"; at: number } | null>(null);

  const table = $derived(getAt(edits.doc, path));
  const obj = $derived(table !== null && typeof table === "object" && !Array.isArray(table) ? (table as Obj) : {});
  const numAt = (k: string) => (typeof obj[k] === "number" ? (obj[k] as number) : undefined);
  const lo = $derived(numAt(pair.lo.key));
  const hi = $derived(numAt(pair.hi.key));
  /** Measured on the map: over its length or height, in pixels. */
  const axis = $derived(axisRange(parent, pair.lo.key, edits.length, edits.height));
  const range = $derived.by((): [number, number] | null => {
    if (axis) return axis;
    const a = pair.lo.min ?? pair.hi.min;
    const b = pair.hi.max ?? pair.lo.max;
    return a !== undefined && b !== undefined ? [a, b] : null;
  });
  const integer = $derived(pair.lo.kind === "integer" || axis !== null);
  const step = $derived(integer ? 1 : range ? (range[1] - range[0]) / 100 : "any");
  /** Each end's default: its help's, else the end of the range it sits at. */
  const loDef = $derived(pair.lo.def ?? range?.[0]);
  const hiDef = $derived(pair.hi.def ?? range?.[1]);
  const loAt = $derived(held?.which === "lo" ? held.at : (lo ?? loDef ?? 0));
  const hiAt = $derived(held?.which === "hi" ? held.at : (hi ?? hiDef ?? 0));
  const span = $derived(range ? Math.max(1e-9, range[1] - range[0]) : 1);
  const pct = (v: number) => (range ? Math.min(100, Math.max(0, ((v - range[0]) / span) * 100)) : 0);

  /** One end set (or taken out): one undo step. With the far end set alone on the map, the near
   * one is written too, so the table reads `{ top = 0, bottom = 100 }`, never `{ bottom = 100 }`. */
  function put(k: string, v: number | undefined) {
    const next: Obj = { ...obj };
    if (v === undefined) delete next[k];
    else next[k] = v;
    const near = pair.lo.key;
    if (axis && k === pair.hi.key && v !== undefined && next[near] === undefined) next[near] = axis[0];
    if (Object.keys(next).length === 0) edits.unset(path, keep);
    else edits.set(path, next as Json);
  }

  function numberOf(e: Event): number | undefined {
    const s = (e.currentTarget as HTMLInputElement).value;
    if (s.trim() === "") return undefined;
    const n = Number(s);
    return Number.isFinite(n) ? n : undefined;
  }

  /** A slider's end: kept on its side of the other. */
  function slide(which: "lo" | "hi", e: Event) {
    const v = numberOf(e);
    if (v === undefined) return;
    const kept = which === "lo" ? Math.min(v, hiAt) : Math.max(v, loAt);
    (e.currentTarget as HTMLInputElement).value = String(kept);
    if (!live && e.type === "input") {
      held = { which, at: kept };
      return;
    }
    held = null;
    put(which === "lo" ? pair.lo.key : pair.hi.key, kept);
  }

  /** Both ends set the wrong way round: nothing fits between them. */
  const crossed = $derived(lo !== undefined && hi !== undefined ? lo > hi : lo !== undefined && hiDef !== undefined && lo > hiDef);
  const name = (f: Field) => (row ? `${within} ${f.key}, ${row.toLowerCase()}` : `${within} ${f.key}`);
  const unit = $derived(axis ? t("modengine.maps_editor.px") : "");
  const valueText = (v: number) => (unit ? `${v} ${unit}` : String(v));
</script>

<div class="pair">
  <div class="ends">
    <input
      class="num"
      type="number"
      min={range?.[0]}
      max={range?.[1]}
      step={integer ? 1 : "any"}
      value={held?.which === "lo" ? held.at : (lo ?? "")}
      placeholder={loDef !== undefined ? String(loDef) : t("modengine.maps_editor.default")}
      title={loDef !== undefined ? t("modengine.maps_editor.default_is", { value: loDef }) : undefined}
      aria-label={name(pair.lo)}
      aria-describedby={describedby}
      onchange={(e) => put(pair.lo.key, numberOf(e))}
    />
    <span class="to" aria-hidden="true">{t("modengine.maps_editor.to")}</span>
    <input
      class="num"
      type="number"
      min={range?.[0]}
      max={range?.[1]}
      step={integer ? 1 : "any"}
      value={held?.which === "hi" ? held.at : (hi ?? "")}
      placeholder={hiDef !== undefined ? String(hiDef) : t("modengine.maps_editor.default")}
      title={hiDef !== undefined ? t("modengine.maps_editor.default_is", { value: hiDef }) : undefined}
      aria-label={name(pair.hi)}
      aria-describedby={describedby}
      onchange={(e) => put(pair.hi.key, numberOf(e))}
    />
    {#if unit}<span class="unit" aria-hidden="true">{unit}</span>{/if}
  </div>
  {#if crossed}<p class="crossed" role="alert">{t("modengine.maps_editor.pair_crossed", { lo: pair.lo.key, hi: pair.hi.key })}</p>{/if}
  {#if range}
    <!-- Two thumbs on one track; each a native slider, so keys and screen readers work as usual. -->
    <div class="track" style:--lo={`${pct(loAt)}%`} style:--hi={`${pct(hiAt)}%`}>
      <span class="fill" aria-hidden="true"></span>
      <input
        type="range"
        class:unset={lo === undefined}
        min={range[0]}
        max={range[1]}
        {step}
        value={loAt}
        aria-label={name(pair.lo)}
        aria-valuetext={valueText(loAt)}
        oninput={(e) => slide("lo", e)}
        onchange={(e) => !live && slide("lo", e)}
      />
      <input
        type="range"
        class:unset={hi === undefined}
        min={range[0]}
        max={range[1]}
        {step}
        value={hiAt}
        aria-label={name(pair.hi)}
        aria-valuetext={valueText(hiAt)}
        oninput={(e) => slide("hi", e)}
        onchange={(e) => !live && slide("hi", e)}
      />
    </div>
  {/if}
</div>

<style>
  .pair {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .ends {
    display: flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .num {
    flex: 1 1 0;
    min-width: 0;
    max-width: calc(var(--qm-text-13) * 8.6);
  }

  .to,
  .unit {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .crossed {
    margin: 0;
    color: var(--qm-danger);
    font-size: var(--qm-text-12);
  }

  .track {
    position: relative;
    height: 18px;
  }

  /* The track, and the part between the ends. */
  .track::before,
  .fill {
    content: "";
    position: absolute;
    top: 50%;
    height: 4px;
    border-radius: 2px;
    transform: translateY(-50%);
  }

  .track::before {
    right: 0;
    left: 0;
    background: var(--qm-border-strong);
  }

  .fill {
    left: var(--lo);
    width: calc(var(--hi) - var(--lo));
    background: var(--qm-accent);
  }

  .track input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    background: none;
    appearance: none;
    pointer-events: none;
  }

  /* Only the thumbs take the pointer, so either can be dragged where the inputs overlap. */
  .track input::-webkit-slider-thumb {
    width: 14px;
    height: 14px;
    border: 2px solid var(--qm-accent);
    border-radius: 50%;
    background: var(--qm-canvas);
    appearance: none;
    cursor: pointer;
    pointer-events: auto;
  }

  .track input::-moz-range-thumb {
    width: 10px;
    height: 10px;
    border: 2px solid var(--qm-accent);
    border-radius: 50%;
    background: var(--qm-canvas);
    cursor: pointer;
    pointer-events: auto;
  }

  /* An end not set sits at its default, drawn plainer than one set. */
  .track input.unset::-webkit-slider-thumb {
    border-color: var(--qm-text-muted);
  }

  .track input:focus-visible {
    box-shadow: none;
  }

  .track input:focus-visible::-webkit-slider-thumb {
    box-shadow: var(--qm-focus-ring);
  }
</style>
