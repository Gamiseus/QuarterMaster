<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Select } from "../../../components/ui";
  import type { OverlayDef, VehicleOverlay } from "../../../lib/bindings";
  import { cleanDef, numOf, pairOf, show } from "../../../lib/engine/vehicle";

  interface Props {
    def: OverlayDef;
    shown: VehicleOverlay | undefined;
    onchange: (def: OverlayDef) => void;
  }

  let { def, shown, onchange }: Props = $props();

  function set<K extends keyof OverlayDef>(key: K, value: OverlayDef[K] | null) {
    onchange(cleanDef({ ...def, [key]: value }));
  }

  const UNSET = "";
  const followItems = $derived([
    { value: UNSET, label: t("modengine.overlay_form.follow_body") },
    { value: "turret", label: t("modengine.vehicles_view.game_turret_lower") },
    { value: "target", label: t("modengine.overlay_form.follow_target") },
  ]);
  const layerItems = $derived([
    { value: UNSET, label: t("modengine.common.above_body") },
    { value: "above_turret", label: t("modengine.common.above_turret") },
    { value: "top", label: t("modengine.common.top") },
  ]);
  const whenItems = $derived([
    { value: UNSET, label: t("modengine.common.always") },
    { value: "moving", label: t("modengine.overlay_form.moving") },
    { value: "stopped", label: t("modengine.overlay_form.stopped") },
    { value: "firing", label: t("modengine.overlay_form.firing") },
  ]);
  const gunItems = $derived([
    { value: UNSET, label: t("modengine.overlay_form.either_gun") },
    { value: "main", label: t("modengine.overlay_form.main_gun") },
    { value: "coax", label: t("modengine.overlay_form.machine_gun") },
  ]);
</script>

<div class="form" role="group" aria-label={t("modengine.overlay_form.label", { file: def.file })}>
  <div class="nums">
    <label class="wide" title={t("modengine.overlay_form.an_image_in_the_mod")}><span>{t("modengine.overlay_form.image")}</span><input value={def.file} onchange={(e) => set("file", e.currentTarget.value.trim())} aria-label={t("modengine.overlay_form.image")} /></label>
    {@render pair(t("modengine.overlay_form.f_offset"), t("modengine.overlay_form.f_offset_help"), def.offset, [0, 0], (v) => set("offset", v))}
    {@render pair(t("modengine.overlay_form.f_pivot"), t("modengine.overlay_form.f_pivot_help"), def.pivot, [0, 0], (v) => set("pivot", v))}
    {@render pair(t("modengine.overlay_form.f_size"), t("modengine.overlay_form.f_size_help"), def.size, shown?.image ? [shown.image.width, shown.image.height] : null, (v) => set("size", v))}
    {@render one(t("modengine.overlay_form.f_spin"), t("modengine.overlay_form.f_spin_help"), def.spin, 0, (v) => set("spin", v))}
  </div>
  <div class="selects">
    <Select label={t("modengine.overlay_form.turns_with")} items={followItems} bind:value={() => (def.follows === "body" ? UNSET : (def.follows ?? UNSET)), (v) => set("follows", v || null)} />
    <Select label={t("modengine.overlay_form.drawn")} items={layerItems} bind:value={() => (def.layer === "above_body" ? UNSET : (def.layer ?? UNSET)), (v) => set("layer", v || null)} />
    <Select label={t("modengine.overlay_form.shows")} items={whenItems} bind:value={() => (def.when === "always" ? UNSET : (def.when ?? UNSET)), (v) => set("when", v || null)} />
  </div>
  {#if def.follows === "target"}
    <div class="nums">
      {@render one(t("modengine.overlay_form.f_range"), t("modengine.overlay_form.f_range_help"), def.range, 600, (v) => set("range", v))}
      {@render one(t("modengine.overlay_form.f_turn"), t("modengine.overlay_form.f_turn_help"), def.turn_rate, 180, (v) => set("turn_rate", v))}
    </div>
  {/if}
  {#if def.when === "firing"}
    <div class="selects">
      <Select label={t("modengine.overlay_form.fired_by")} items={gunItems} bind:value={() => (def.gun === "any" ? UNSET : (def.gun ?? UNSET)), (v) => set("gun", v || null)} />
    </div>
    <div class="nums">
      {@render one(t("modengine.overlay_form.f_flash"), t("modengine.overlay_form.f_flash_help"), def.flash, 0.15, (v) => set("flash", v))}
    </div>
  {/if}
</div>

{#snippet one(name: string, title: string, value: number | null | undefined, fallback: number | null, put: (v: number | null) => void)}
  <label {title}><span>{name}</span><input type="number" step="any" value={show(value)} placeholder={fallback === null ? "" : String(fallback)} onchange={(e) => put(numOf(e.currentTarget.value))} aria-label={name} /></label>
{/snippet}

{#snippet pair(name: string, title: string, value: [number, number] | null | undefined, fallback: [number, number] | null, put: (v: [number, number] | null) => void)}
  <label class="wide" {title}>
    <span>{name}</span>
    <input type="number" step="1" value={show(value?.[0])} placeholder={fallback ? String(fallback[0]) : ""} onchange={(e) => put(pairOf(e.currentTarget.value, value, 0))} aria-label={`${name} x`} />
    <input type="number" step="1" value={show(value?.[1])} placeholder={fallback ? String(fallback[1]) : ""} onchange={(e) => put(pairOf(e.currentTarget.value, value, 1))} aria-label={`${name} y`} />
  </label>
{/snippet}

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    padding: var(--qm-space-2);
    border-top: 1px solid var(--qm-border);
  }

  .nums {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--qm-space-1) var(--qm-space-2);
  }

  .nums label {
    display: flex;
    align-items: center;
    gap: var(--qm-space-1);
    min-width: 0;
    font-size: var(--qm-text-12);
  }

  .nums label.wide {
    grid-column: 1 / -1;
  }

  .nums label span {
    flex: none;
    width: 3.6rem;
    color: var(--qm-text-muted);
  }

  .nums input {
    flex: 1;
    min-width: 0;
  }

  .selects {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(8rem, 1fr));
    gap: var(--qm-space-1) var(--qm-space-2);
    font-size: var(--qm-text-12);
  }
</style>
