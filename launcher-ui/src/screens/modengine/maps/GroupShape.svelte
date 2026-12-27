<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Button, IconButton } from "../../../components/ui";
  import { IconClose } from "../../../components/icons";
  import { acrossCurve, alongCurve, groupTree, type Obj, type Path } from "../../../lib/engine/mapedit";
  import { mapEdits } from "../../../lib/stores/mapedits.svelte";

  interface Props {
    spec: Obj;
    path: Path;
    /** The map's length, for the curve along it. */
    length: number;
  }

  let { spec, path, length }: Props = $props();

  /** The game's own pieces and the groups put down before this one: what a near-rule can name. */
  const before = $derived.by(() => {
    const names = groupTree(mapEdits.doc).map((n) => n.name);
    const i = names.indexOf(String(path[path.length - 1]));
    return ["roads", "buildings", "objects", "trees", "rocks", ...names.slice(0, i < 0 ? names.length : i)];
  });
  const nears = $derived(Array.isArray(spec.near) ? (spec.near as Obj[]) : []);

  /** The curve as an outline and a filled area under it; its highest point a little under the top. */
  function line(values: number[], w: number, h: number): { stroke: string; fill: string } {
    const top = Math.max(1, ...values);
    const pts = values.map((v, i) => `${((i / (values.length - 1)) * w).toFixed(1)},${(h - (v / top) * h * 0.8).toFixed(1)}`);
    return { stroke: `M${pts.join(" L")}`, fill: `M0,${h} L${pts.join(" L")} L${w},${h} Z` };
  }
  const across = $derived(line(acrossCurve(spec, mapEdits.height, 48), 200, 48));
  const along = $derived(line(alongCurve(spec, length, 64), 200, 48));
  const num = (e: Event) => {
    const v = (e.currentTarget as HTMLInputElement).value;
    return v.trim() === "" || !Number.isFinite(Number(v)) ? undefined : Number(v);
  };
</script>

<div class="shape">
  <figure class="curves">
    <div class="curve">
      <svg viewBox="0 0 200 48" preserveAspectRatio="none" aria-label={t("modengine.maps_editor.across")} role="img">
        <title>{t("modengine.maps_editor.across_title")}</title>
        <path class="area" d={across.fill} /><path d={across.stroke} />
      </svg>
      <span>{t("modengine.maps_editor.across_short")}</span>
    </div>
    <div class="curve">
      <svg viewBox="0 0 200 48" preserveAspectRatio="none" aria-label={t("modengine.maps_editor.along")} role="img">
        <title>{t("modengine.maps_editor.along_title")}</title>
        <path class="area" d={along.fill} /><path d={along.stroke} />
      </svg>
      <span>{t("modengine.maps_editor.along_short")}</span>
    </div>
    <figcaption>{t("modengine.maps_editor.curves")}</figcaption>
  </figure>

  <div class="near" role="group" aria-label={t("modengine.maps_editor.near")}>
    <div class="near-head">
      <span>{t("modengine.maps_editor.near")}</span>
      <Button size="sm" variant="ghost" title={t("modengine.maps_editor.near_add_title")} onclick={() => mapEdits.set([...path, "near"], [...nears, { group: before[0] ?? "roads", weight: -5, range: 100 }])}>{t("modengine.maps_editor.near_add")}</Button>
    </div>
    {#if nears.length > 0}
      <div class="rule cols" aria-hidden="true">
        <span>{t("modengine.maps_editor.near_group")}</span>
        <span>{t("modengine.maps_editor.near_weight_short")}</span>
        <span></span>
        <span>{t("modengine.maps_editor.near_range_px")}</span>
      </div>
    {/if}
    {#each nears as n, i (i)}
      <div class="rule">
        <select aria-label={t("modengine.maps_editor.near_group")} title={t("modengine.maps_editor.near_group_title")} value={String(n.group ?? "")} onchange={(e) => mapEdits.set([...path, "near", i, "group"], e.currentTarget.value)}>
          {#each before as b (b)}<option value={b}>{b}</option>{/each}
        </select>
        <input type="range" min="-10" max="10" step="1" value={typeof n.weight === "number" ? n.weight : 0} aria-label={t("modengine.maps_editor.near_weight")} title={t("modengine.maps_editor.near_weight_title")} oninput={(e) => mapEdits.set([...path, "near", i, "weight"], num(e))} />
        <output>{typeof n.weight === "number" ? n.weight : 0}</output>
        <input class="range" type="number" min="0" placeholder={t("modengine.maps_editor.near_range")} value={typeof n.range === "number" ? n.range : ""} aria-label={t("modengine.maps_editor.near_range")} title={t("modengine.maps_editor.near_range_title")} onchange={(e) => mapEdits.set([...path, "near", i, "range"], num(e))} />
        <IconButton icon={IconClose} label={t("modengine.maps_editor.near_remove")} onclick={() => (nears.length === 1 ? mapEdits.unset([...path, "near"], path.length) : mapEdits.set([...path, "near", i], undefined))} />
      </div>
    {/each}
  </div>
</div>

<style>
  .shape {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
  }

  .curves {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--qm-space-2);
    margin: 0;
  }

  .curve {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: var(--qm-text-12);
    color: var(--qm-text-muted);
  }

  .curve svg {
    width: 100%;
    height: calc(var(--qm-text-13) * 3.7);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-canvas);
  }

  .curve path.area {
    fill: var(--qm-accent);
    opacity: 0.18;
    stroke: none;
  }

  .curve path:not(.area) {
    fill: none;
    stroke: var(--qm-accent);
    stroke-width: 1.5;
    vector-effect: non-scaling-stroke;
  }

  figcaption {
    grid-column: 1 / -1;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .near-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: var(--qm-text-12);
    font-weight: 600;
  }

  .rule {
    display: grid;
    grid-template-columns: minmax(calc(var(--qm-text-13) * 6.2), 1fr) minmax(calc(var(--qm-text-13) * 4.9), 1fr) calc(var(--qm-text-13) * 2.2) calc(var(--qm-text-13) * 5.5) auto;
    align-items: center;
    gap: var(--qm-space-1);
    padding: 2px 0;
    font-size: var(--qm-text-12);
  }

  .rule.cols {
    padding: 0;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .rule select,
  .rule input {
    min-width: 0;
  }

  .rule input[type="range"] {
    accent-color: var(--qm-accent);
  }

  output {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
</style>
