<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Button, Checkbox, Select } from "../../../components/ui";
  import type { StructureZone } from "../../../lib/bindings";
  import { DEFAULT_THICKNESS, KINDS, STATES, fmt, kindOf, reshapedAs, round, standable, statesOf, tidied, withCorner, withoutCorner, type Shape, type State } from "../../../lib/engine/structures";

  interface Props {
    zone: StructureZone;
    index: number;
    count: number;
    onchange: (z: StructureZone) => void;
    onmove: (dir: -1 | 1) => void;
    onduplicate: () => void;
    oncoverbeside: () => void;
    ondelete: () => void;
  }

  let { zone, index, count, onchange, onmove, onduplicate, oncoverbeside, ondelete }: Props = $props();

  const kind = $derived(kindOf(zone));
  const isCover = $derived(kind.value === "cover");
  const canStand = $derived(standable(zone));
  const kindItems = $derived(KINDS.map((k) => ({ value: k.value, label: k.label })));
  const shapeItems: { value: Shape; label: string }[] = $derived([
    { value: "line", label: t("modengine.structures_view.tool_line") },
    { value: "box", label: t("modengine.structures_view.tool_box") },
    { value: "circle", label: t("modengine.structures_view.tool_circle") },
    { value: "poly", label: t("modengine.structures_view.tool_poly") },
  ]);
  type Tri = "kind" | "yes" | "no";
  const triOf = (v: boolean | null): Tri => (v === null ? "kind" : v ? "yes" : "no");
  const fromTri = (t: Tri): boolean | null => (t === "kind" ? null : t === "yes");
  const sightItems = $derived<{ value: Tri; label: string }[]>([
    { value: "kind", label: kind.sight ? t("modengine.zone_card.as_kind_passes", { kind: kind.label.toLowerCase() }) : t("modengine.zone_card.as_kind_blocked", { kind: kind.label.toLowerCase() }) },
    { value: "yes", label: t("modengine.zone_card.passes") },
    { value: "no", label: t("modengine.zone_card.blocked") },
  ]);
  const moveItems = $derived<{ value: Tri; label: string }[]>([
    { value: "kind", label: kind.move ? t("modengine.zone_card.as_kind_passes", { kind: kind.label.toLowerCase() }) : t("modengine.zone_card.as_kind_blocked", { kind: kind.label.toLowerCase() }) },
    { value: "yes", label: t("modengine.zone_card.passes") },
    { value: "no", label: t("modengine.zone_card.blocked") },
  ]);
  const facingItems = $derived(
    [
      { value: "all", label: t("modengine.zone_card.all_round") },
      { value: "out", label: t("modengine.zone_card.from_outside") },
      { value: "in", label: t("modengine.zone_card.from_inside") },
      ...(zone.shape === "line"
        ? [
            { value: "left", label: t("modengine.zone_card.from_left") },
            { value: "right", label: t("modengine.zone_card.from_right") },
          ]
        : []),
    ],
  );
  const states = $derived(statesOf(zone));

  function set(part: Partial<StructureZone>) {
    onchange(tidied({ ...zone, ...part }));
  }

  /** A typed number, or null for an empty box; the box shows the value again otherwise. */
  function num(input: HTMLInputElement, now: number | null, min?: number, max?: number): number | null | undefined {
    const v = input.value.trim();
    if (v === "") return null;
    const n = Number(v);
    if (!Number.isFinite(n) || (min !== undefined && n < min) || (max !== undefined && n > max)) {
      input.value = now === null ? "" : fmt(now);
      return undefined;
    }
    return round(n);
  }

  function setNum(key: "cover" | "resist" | "thickness", input: HTMLInputElement, min: number, max?: number) {
    const n = num(input, zone[key], min, max);
    if (n !== undefined) set({ [key]: n });
  }

  function setPoint(i: number, axis: 0 | 1, input: HTMLInputElement) {
    const p = zone.points[i];
    if (!p) return;
    const n = num(input, p[axis]);
    if (n === undefined || n === null) {
      input.value = fmt(p[axis]);
      return;
    }
    const q: [number, number] = axis === 0 ? [n, p[1]] : [p[0], n];
    set({ points: zone.points.map((x, k) => (k === i ? q : x)) });
  }

  function setRadius(input: HTMLInputElement) {
    const n = num(input, zone.radius, 0.5);
    if (n === undefined || n === null) {
      input.value = fmt(zone.radius ?? 0);
      return;
    }
    set({ radius: n });
  }

  function toggleState(s: State, on: boolean) {
    const now = new Set(states);
    if (on) now.add(s);
    else now.delete(s);
    if (now.size === 0) return;
    const list = STATES.filter((x) => now.has(x));
    // Standing and fortified is the default: written as nothing.
    const plain = list.length === 2 && list[0] === "standing" && list[1] === "fortified";
    set({ when: plain ? [] : list });
  }

  const pointNames = $derived(
    zone.shape === "line" ? [t("modengine.zone_card.point_from"), t("modengine.zone_card.point_to")] : zone.shape === "box" ? [t("modengine.zone_card.point_corner"), t("modengine.zone_card.point_corner")] : zone.shape === "circle" ? [t("modengine.zone_card.point_middle")] : zone.points.map((_, i) => `${i + 1}`),
  );
</script>

<section class="card" aria-label={t("modengine.zone_card.zone")}>
  <div class="row head">
    <h3 class="title">{t("modengine.zone_card.zone_n", { n: index + 1, count })}</h3>
    <span class="swatch" style:background={kind.colour} aria-hidden="true"></span>
  </div>
  <label class="field">
    <span>{t("common.name")}</span>
    <input type="text" value={zone.name ?? ""} placeholder={t("modengine.zone_card.none_paren")} onchange={(e) => set({ name: e.currentTarget.value.trim() || null })} aria-label={t("modengine.zone_card.zone_name")} />
  </label>
  <Select label={t("modengine.zone_card.kind")} items={kindItems} bind:value={() => zone.kind ?? "cover", (v) => v !== undefined && set({ kind: v === "cover" ? null : v })} />
  <p class="qm-muted small">{kind.text}</p>
  <Select label={t("modengine.zone_card.sight")} items={sightItems} bind:value={() => triOf(zone.sight), (v) => v !== undefined && set({ sight: fromTri(v) })} disabled={isCover} />
  <Select label={t("modengine.zone_card.movement")} items={moveItems} bind:value={() => triOf(zone.move), (v) => v !== undefined && set({ move: fromTri(v) })} disabled={isCover} />
  {#if isCover}
    <p class="qm-muted small">{t("modengine.zone_card.a_soldier_stands_here_so")}</p>
  {/if}

  <div class="nums">
    <label title={t("modengine.zone_card.cover_for_a_soldier_standing")}><span>{t("modengine.zone_card.cover")}</span><input type="number" min="0" max="100" step="1" value={zone.cover === null ? "" : fmt(zone.cover)} placeholder={t("modengine.zone_card.none")} disabled={!canStand} onchange={(e) => setNum("cover", e.currentTarget, 0, 100)} aria-label={t("modengine.zone_card.cover")} /></label>
    <label title={t("modengine.zone_card.taken_off_the_shooter_s")}><span>{t("modengine.zone_card.resist")}</span><input type="number" min="0" max="100" step="1" value={zone.resist === null ? "" : fmt(zone.resist)} placeholder={t("modengine.zone_card.none")} disabled={!canStand} onchange={(e) => setNum("resist", e.currentTarget, 0, 100)} aria-label={t("modengine.zone_card.resist")} /></label>
  </div>
  {#if !canStand}
    <p class="qm-muted small">{t("modengine.zone_card.soldiers_can_t_stand_in")}</p>
  {/if}
  <Select label={t("modengine.zone_card.covers_against_shooters")} items={facingItems} bind:value={() => zone.facing ?? "all", (v) => v !== undefined && set({ facing: v === "all" ? null : v })} disabled={!((zone.cover ?? 0) > 0)} />

  <fieldset class="states">
    <legend class="small">{t("modengine.zone_card.holds_while")}</legend>
    {#each STATES as s (s)}
      <Checkbox label={s === "standing" ? t("modengine.zone_card.standing") : s === "fortified" ? t("modengine.zone_card.fortified") : t("modengine.zone_card.destroyed")} bind:checked={() => states.includes(s), (v) => toggleState(s, v)} />
    {/each}
  </fieldset>

  <Select label={t("modengine.zone_card.shape")} items={shapeItems} bind:value={() => zone.shape as Shape, (v) => v !== undefined && onchange(reshapedAs(zone, v))} />
  <div class="points">
    {#each zone.points as p, i (i)}
      <div class="point">
        <span class="small pname">{pointNames[i] ?? i + 1}</span>
        <input type="number" step="1" value={fmt(p[0])} onchange={(e) => setPoint(i, 0, e.currentTarget)} aria-label={`${pointNames[i] ?? i + 1} x`} />
        <input type="number" step="1" value={fmt(p[1])} onchange={(e) => setPoint(i, 1, e.currentTarget)} aria-label={`${pointNames[i] ?? i + 1} y`} />
        {#if zone.shape === "poly"}
          <button type="button" class="mini" title={t("modengine.zone_card.add_a_corner_after_this")} onclick={() => onchange(withCorner(zone, i))}>+</button>
          <button type="button" class="mini" title={t("modengine.zone_card.remove_this_corner")} disabled={zone.points.length <= 3} onclick={() => onchange(withoutCorner(zone, i))}>-</button>
        {/if}
      </div>
    {/each}
  </div>
  <div class="nums">
    {#if zone.shape === "circle"}
      <label><span>{t("modengine.zone_card.radius")}</span><input type="number" min="0.5" step="1" value={fmt(zone.radius ?? 0)} onchange={(e) => setRadius(e.currentTarget)} aria-label={t("modengine.zone_card.radius")} /></label>
    {/if}
    {#if zone.shape === "line"}
      <label title={t("modengine.zone_card.width_help", { n: DEFAULT_THICKNESS })}><span>{t("modengine.zone_card.width")}</span><input type="number" min="0.5" step="1" value={zone.thickness === null ? "" : fmt(zone.thickness)} placeholder={String(DEFAULT_THICKNESS)} onchange={(e) => setNum("thickness", e.currentTarget, 0.5)} aria-label={t("modengine.zone_card.line_width")} /></label>
    {/if}
  </div>

  <div class="buttons">
    <Button size="sm" disabled={index === 0} title={t("modengine.zone_card.earlier_zones_decide_a_soldier")} onclick={() => onmove(-1)}>{t("modengine.zone_card.earlier")}</Button>
    <Button size="sm" disabled={index === count - 1} onclick={() => onmove(1)}>{t("modengine.zone_card.later")}</Button>
    <Button size="sm" onclick={onduplicate}>{t("modengine.zone_card.duplicate")}</Button>
    <Button size="sm" title={t("modengine.zone_card.lay_a_strip_of_cover")} onclick={oncoverbeside}>{t("modengine.zone_card.cover_beside")}</Button>
    <Button size="sm" variant="danger" onclick={ondelete}>{t("common.delete")}</Button>
  </div>
</section>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    padding-bottom: var(--qm-space-3);
    border-bottom: 1px solid var(--qm-border);
  }

  .head {
    justify-content: space-between;
  }

  .title {
    margin: 0;
    font-family: var(--qm-font-stencil);
    font-size: var(--qm-text-13);
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  .swatch {
    width: 14px;
    height: 14px;
    border-radius: 2px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .small {
    font-size: var(--qm-text-12);
  }

  p {
    margin: 0;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: var(--qm-text-12);
  }

  .field span {
    color: var(--qm-text-muted);
  }

  input {
    width: 100%;
    min-width: 0;
    padding: 2px var(--qm-space-1);
    border: 1px solid var(--qm-border-strong);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-surface);
    color: var(--qm-text);
    font: inherit;
    font-variant-numeric: tabular-nums;
  }

  input:focus-visible {
    box-shadow: var(--qm-focus-ring);
    outline: none;
  }

  .nums {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--qm-space-1) var(--qm-space-2);
  }

  .nums:empty {
    display: none;
  }

  .nums label {
    display: flex;
    align-items: center;
    gap: var(--qm-space-1);
    min-width: 0;
    font-size: var(--qm-text-12);
  }

  .nums label span {
    flex: none;
    width: 2.8rem;
    color: var(--qm-text-muted);
  }

  .states {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
    margin: 0;
    padding: 0;
    border: 0;
  }

  .states legend {
    margin-bottom: var(--qm-space-1);
    padding: 0;
    color: var(--qm-text-muted);
  }

  .points {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
  }

  .point {
    display: flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .pname {
    flex: none;
    width: 3.4rem;
    color: var(--qm-text-muted);
  }

  .mini {
    flex: none;
    width: 1.6rem;
    padding: 1px 0;
    border: 1px solid var(--qm-border-strong);
    border-radius: var(--qm-radius-sm);
    background: none;
    color: var(--qm-text);
    font: inherit;
    cursor: pointer;
  }

  .mini:disabled {
    cursor: default;
    opacity: 0.5;
  }

  .buttons {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--qm-space-1);
  }
</style>
