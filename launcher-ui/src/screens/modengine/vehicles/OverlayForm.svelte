<script lang="ts">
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
  const followItems = [
    { value: UNSET, label: "the body" },
    { value: "turret", label: "the game's turret" },
    { value: "target", label: "its target" },
  ];
  const layerItems = [
    { value: UNSET, label: "above body" },
    { value: "above_turret", label: "above turret" },
    { value: "top", label: "top" },
  ];
  const whenItems = [
    { value: UNSET, label: "always" },
    { value: "moving", label: "while it moves" },
    { value: "stopped", label: "while it stands" },
    { value: "firing", label: "as it fires" },
  ];
  const gunItems = [
    { value: UNSET, label: "either gun" },
    { value: "main", label: "the main gun" },
    { value: "coax", label: "the machine gun" },
  ];
</script>

<div class="form" role="group" aria-label={`Overlay ${def.file}`}>
  <div class="nums">
    <label class="wide" title="An image in the mod, drawn as the game draws vehicles: seen from above, the front at the bottom."><span>Image</span><input value={def.file} onchange={(e) => set("file", e.currentTarget.value.trim())} aria-label="Image" /></label>
    {@render pair("Offset", "Where its pivot sits, from the middle of the vehicle's picture, in game pixels: right and down as the picture lies.", def.offset, [0, 0], (v) => set("offset", v))}
    {@render pair("Pivot", "The point it turns about, from its middle.", def.pivot, [0, 0], (v) => set("pivot", v))}
    {@render pair("Size", "The size it is drawn at, in game pixels. Empty: its picture's own.", def.size, shown?.image ? [shown.image.width, shown.image.height] : null, (v) => set("size", v))}
    {@render one("Spin", "Degrees a second it turns on its own, as a rotor does.", def.spin, 0, (v) => set("spin", v))}
  </div>
  <div class="selects">
    <Select label="Turns with" items={followItems} bind:value={() => (def.follows === "body" ? UNSET : (def.follows ?? UNSET)), (v) => set("follows", v || null)} />
    <Select label="Drawn" items={layerItems} bind:value={() => (def.layer === "above_body" ? UNSET : (def.layer ?? UNSET)), (v) => set("layer", v || null)} />
    <Select label="Shows" items={whenItems} bind:value={() => (def.when === "always" ? UNSET : (def.when ?? UNSET)), (v) => set("when", v || null)} />
  </div>
  {#if def.follows === "target"}
    <div class="nums">
      {@render one("Range", "How near an enemy it turns to, in game pixels.", def.range, 600, (v) => set("range", v))}
      {@render one("Turn", "Degrees a second it turns.", def.turn_rate, 180, (v) => set("turn_rate", v))}
    </div>
  {/if}
  {#if def.when === "firing"}
    <div class="selects">
      <Select label="Fired by" items={gunItems} bind:value={() => (def.gun === "any" ? UNSET : (def.gun ?? UNSET)), (v) => set("gun", v || null)} />
    </div>
    <div class="nums">
      {@render one("Flash", "Seconds it shows after a shot.", def.flash, 0.15, (v) => set("flash", v))}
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
