<script lang="ts">
  import { Checkbox, Select } from "../../../components/ui";
  import type { TurretDef, TurretGunDef, VehicleTurret } from "../../../lib/bindings";
  import { cleanDef, numOf, pairOf, show } from "../../../lib/engine/vehicle";

  interface Props {
    def: TurretDef;
    /** As the view settles it: what an unset key falls back to. */
    shown: VehicleTurret | undefined;
    /** What it may sit on: body, turret and the other turrets' ids. */
    parents: string[];
    onchange: (def: TurretDef) => void;
  }

  let { def, shown, parents, onchange }: Props = $props();

  function set<K extends keyof TurretDef>(key: K, value: TurretDef[K] | null) {
    onchange(cleanDef({ ...def, [key]: value }));
  }

  function setGun<K extends keyof TurretGunDef>(key: K, value: TurretGunDef[K] | null) {
    onchange(cleanDef({ ...def, gun: { ...(def.gun ?? {}), [key]: value } }));
  }

  const UNSET = "";
  const parentItems = $derived(parents.filter((p) => p !== def.id).map((p) => ({ value: p, label: p === "body" ? "body (the hull)" : p === "turret" ? "turret (the game's)" : p })));
  const inherited = (v: string | undefined) => ({ value: UNSET, label: `as its parent${v ? ` (${v.replace("_", " ")})` : ""}` });
  const targetItems = $derived([inherited(shown?.targets), ...["any", "soldiers", "vehicles"].map((v) => ({ value: v, label: v }))]);
  const layerItems = $derived([inherited(shown?.layer), ...["above_body", "above_turret", "top"].map((v) => ({ value: v, label: v.replace("_", " ") }))]);
  const whenItems = [
    { value: UNSET, label: "always" },
    { value: "manned", label: "while the gunner is in" },
    { value: "unmanned", label: "while the gunner is out" },
  ];
  const aimItems = [
    { value: UNSET, label: "with its parent" },
    { value: "target", label: "at its own target" },
  ];
  const aims = $derived(def.aims === "target");
</script>

<div class="form" role="group" aria-label={`Turret ${def.id}`}>
  <div class="nums">
    <label title="Its name among the vehicle's turrets; a turret on it names it as its parent."><span>Id</span><input value={def.id} onchange={(e) => set("id", e.currentTarget.value.trim())} aria-label="Id" /></label>
    <label class="wide" title="An image in the mod, drawn as the game draws vehicles: seen from above, the front at the bottom. Empty: a bare mount with no picture."><span>Image</span><input value={def.file ?? ""} placeholder="none" onchange={(e) => set("file", e.currentTarget.value.trim() || null)} aria-label="Image" /></label>
  </div>
  <div class="selects">
    <Select label="Sits on" items={parentItems} bind:value={() => def.parent ?? "body", (v) => set("parent", v === "body" ? null : v)} />
    <Select label="Points" items={aimItems} bind:value={() => def.aims ?? UNSET, (v) => set("aims", v || null)} />
  </div>
  <div class="nums">
    {@render pair("Offset", "Where its pivot sits, from its parent's pivot, in game pixels: right and down as its parent's picture lies.", def.offset, [0, 0], (v) => set("offset", v))}
    {@render pair("Pivot", "The point it turns about, from the middle of its picture.", def.pivot, [0, 0], (v) => set("pivot", v))}
    {@render pair("Size", "The size it is drawn at, in game pixels. Empty: its picture's own.", def.size, shown?.image ? [shown.image.width, shown.image.height] : null, (v) => set("size", v))}
    {@render one("Rests at", "Degrees from its parent's front where it rests, clockwise.", def.facing, 0, (v) => set("facing", v))}
  </div>
  {#if aims}
    <div class="arc">
      <Checkbox label="All the way round" checked={!def.arc} onCheckedChange={(c) => set("arc", c ? null : [-90, 90])} />
      {#if def.arc}
        {@const arc = def.arc}
        <div class="nums">
          {@render one("From", "How far it turns counterclockwise of where it rests, in degrees (a negative number). Drag the arc's ends on the drawing.", arc[0], null, (v) => set("arc", [v ?? 0, arc[1]]))}
          {@render one("To", "How far it turns clockwise of where it rests, in degrees.", arc[1], null, (v) => set("arc", [arc[0], v ?? 0]))}
        </div>
      {/if}
    </div>
    <div class="nums">
      {@render one("Turn", "Degrees a second it turns.", def.turn_rate, 120, (v) => set("turn_rate", v))}
    </div>
  {/if}
  <div class="nums">
    {@render one("Range", "How near an enemy it takes as a target, in game pixels. Empty: its parent's.", def.range, shown?.range ?? 600, (v) => set("range", v))}
  </div>
  <div class="selects">
    <Select label="Takes" items={targetItems} bind:value={() => def.targets ?? UNSET, (v) => set("targets", v || null)} />
    <Select label="Drawn" items={layerItems} bind:value={() => def.layer ?? UNSET, (v) => set("layer", v || null)} />
    <Select label="Shows" items={whenItems} bind:value={() => (def.when === "always" ? UNSET : (def.when ?? UNSET)), (v) => set("when", v || null)} />
  </div>
  <Checkbox label="A gun on it" checked={!!def.gun} onCheckedChange={(c) => set("gun", c ? {} : null)} />
  {#if def.gun}
    {@const g = def.gun}
    <div class="nums gun">
      <label class="wide" title="The ordnance each shot leaves as (an id from the mod's [[ordnance]] or the game's). Empty: a machine gun."><span>Fires</span><input value={g.fires ?? ""} placeholder="machine gun" onchange={(e) => setGun("fires", e.currentTarget.value.trim() || null)} aria-label="Fires" /></label>
      {@render pair("Muzzle", "Where the rounds leave, from its pivot, as its picture lies. Drag the red dot on the drawing.", g.muzzle, [0, 0], (v) => setGun("muzzle", v))}
      {@render one("Cone", "Degrees off its target it still fires at.", g.cone, 10, (v) => setGun("cone", v))}
      {@render pair("Burst", "Rounds a burst, at least and at most.", g.burst, null, (v) => setGun("burst", v ? [Math.max(1, Math.round(v[0])), Math.max(1, Math.round(v[1]))] : null))}
      {@render one("Between", "Seconds between rounds in a burst.", g.interval, null, (v) => setGun("interval", v))}
      {@render one("Reload", "Seconds between bursts.", g.reload, null, (v) => setGun("reload", v))}
      {@render one("Rounds", "Rounds it carries. Empty: no limit.", g.ammo, null, (v) => setGun("ammo", v === null ? null : Math.max(0, Math.round(v))))}
      {@render one("Damage", "A machine gun's hit, in percent of the game's.", g.damage, 100, (v) => setGun("damage", v))}
      <label class="wide" title="The game sound it plays, by its name (fifty, mg42Sound). Empty: the game's machine gun."><span>Sound</span><input value={g.sound ?? ""} placeholder="the game's" onchange={(e) => setGun("sound", e.currentTarget.value.trim() || null)} aria-label="Sound" /></label>
    </div>
  {/if}
</div>

{#snippet one(name: string, title: string, value: number | null | undefined, fallback: number | null, put: (v: number | null) => void)}
  <label {title}><span>{name}</span><input type="number" step="1" value={show(value)} placeholder={fallback === null ? "" : String(fallback)} onchange={(e) => put(numOf(e.currentTarget.value))} aria-label={name} /></label>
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

  .arc {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
  }

  .gun {
    padding-left: var(--qm-space-2);
    border-left: 2px solid var(--qm-border);
  }
</style>
