<script lang="ts" module>
  import { fieldsAt } from "../../../lib/engine/inspect";

  const TURRET = fieldsAt("qm.toml", ["vehicles", "x", "turrets", 0]);
  const FILE = TURRET.find((f) => f.key === "file");
  const FIRES = TURRET.find((f) => f.key === "gun")?.fields?.find((f) => f.key === "fires");
</script>

<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { call } from "../../../lib/api";
  import { Checkbox, Combo, Select, type ComboItem } from "../../../components/ui";
  import { commands, type EngineSound, type FlameDef, type TurretDef, type TurretGunDef, type VehicleTurret } from "../../../lib/bindings";
  import type { Field } from "../../../lib/engine/mapedit";
  import { offersFor, readOffers } from "../../../lib/engine/offers";
  import { engine } from "../../../lib/stores/engine.svelte";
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

  const offers = (f: Field | undefined): ComboItem[] => (f ? offersFor(f, "turrets") : []);

  let games = $state.raw<EngineSound[]>([]);
  $effect(() => {
    if (def.gun && engine.folder) call(commands.engineSounds(engine.folder, [])).then((got) => (games = got)).catch(() => {});
  });
  /** What a round can sound like: a sound file of the mod's assets by its name, or one of the game's,
   * those of a set each by its number. */
  const soundItems = $derived([
    ...new Map(
      [
        ...engine.tree.flatMap((e) => /^assets\/(?:.*\/)?([^/]+)\.(?:ogg|wav|mp3)$/i.exec(e.path)?.[1] ?? []),
        ...games.flatMap((s) => (s.files > 1 ? Array.from({ length: s.files }, (_, i) => `${s.name}${i + 1}`) : [s.name])),
      ].map((value) => [value, { value, label: "" }]),
    ).values(),
  ]);

  const UNSET = "";
  const parentItems = $derived(parents.filter((p) => p !== def.id).map((p) => ({ value: p, label: p === "body" ? t("modengine.turret_form.parent_body") : p === "turret" ? t("modengine.turret_form.parent_turret") : p })));
  const inherited = (v: string | undefined) => ({ value: UNSET, label: v ? t("modengine.turret_form.as_parent_value", { value: v.replace("_", " ") }) : t("modengine.turret_form.as_parent") });
  const targetItems = $derived([inherited(shown?.targets), ...["any", "soldiers", "vehicles"].map((v) => ({ value: v, label: v }))]);
  const layerItems = $derived([inherited(shown?.layer), ...["above_body", "above_turret", "top"].map((v) => ({ value: v, label: v.replace("_", " ") }))]);
  const whenItems = $derived([
    { value: UNSET, label: t("modengine.common.always") },
    { value: "manned", label: t("modengine.turret_form.manned") },
    { value: "unmanned", label: t("modengine.turret_form.unmanned") },
  ]);
  const aimItems = $derived([
    { value: UNSET, label: t("modengine.turret_form.aim_parent") },
    { value: "target", label: t("modengine.turret_form.aim_target") },
  ]);
  const crewItems = $derived([
    { value: UNSET, label: t("modengine.turret_form.crew_gunner") },
    { value: "driver", label: t("modengine.turret_form.crew_driver") },
    { value: "any", label: t("modengine.turret_form.crew_any") },
    { value: "none", label: t("modengine.turret_form.crew_none") },
  ]);
  const aims = $derived(def.aims === "target");

  function setFlame<K extends keyof FlameDef>(key: K, value: FlameDef[K] | null) {
    setGun("flame", { ...(def.gun?.flame ?? {}), [key]: value });
  }
</script>

<div class="form" role="group" aria-label={t("modengine.turret_form.label", { id: def.id })}>
  <div class="qm-nums">
    <label title={t("modengine.turret_form.its_name_among_the_vehicle")}><span>{t("modengine.turret_form.id")}</span><input value={def.id} onchange={(e) => set("id", e.currentTarget.value.trim())} aria-label={t("modengine.turret_form.id")} /></label>
    <label class="wide" title={t("modengine.turret_form.an_image_in_the_mod")}><span>{t("modengine.turret_form.image")}</span><Combo label={t("modengine.turret_form.image")} value={def.file ?? ""} items={offers(FILE)} placeholder={t("modengine.zone_card.none")} onchange={(v) => set("file", v.trim() || null)} /></label>
  </div>
  <div class="selects">
    <Select label={t("modengine.turret_form.sits_on")} items={parentItems} bind:value={() => def.parent ?? "body", (v) => set("parent", v === "body" ? null : v)} />
    <Select label={t("modengine.turret_form.points")} items={aimItems} bind:value={() => def.aims ?? UNSET, (v) => set("aims", v || null)} />
  </div>
  <div class="qm-nums">
    {@render pair(t("modengine.turret_form.f_offset"), t("modengine.turret_form.f_offset_help"), def.offset, [0, 0], (v) => set("offset", v))}
    {@render pair(t("modengine.turret_form.f_pivot"), t("modengine.turret_form.f_pivot_help"), def.pivot, [0, 0], (v) => set("pivot", v))}
    {@render pair(t("modengine.turret_form.f_size"), t("modengine.turret_form.f_size_help"), def.size, shown?.image ? [shown.image.width, shown.image.height] : null, (v) => set("size", v))}
    {@render one(t("modengine.turret_form.f_rests_at"), t("modengine.turret_form.f_rests_at_help"), def.facing, 0, (v) => set("facing", v))}
  </div>
  {#if aims}
    <div class="arc">
      <Checkbox label={t("modengine.turret_form.all_the_way_round")} checked={!def.arc} onCheckedChange={(c) => set("arc", c ? null : [-90, 90])} />
      {#if def.arc}
        {@const arc = def.arc}
        <div class="qm-nums">
          {@render one(t("modengine.turret_form.f_from"), t("modengine.turret_form.f_from_help"), arc[0], null, (v) => set("arc", [v ?? 0, arc[1]]))}
          {@render one(t("modengine.turret_form.f_to"), t("modengine.turret_form.f_to_help"), arc[1], null, (v) => set("arc", [arc[0], v ?? 0]))}
        </div>
      {/if}
    </div>
    <div class="qm-nums">
      {@render one(t("modengine.turret_form.f_turn"), t("modengine.turret_form.f_turn_help"), def.turn_rate, 120, (v) => set("turn_rate", v))}
    </div>
  {/if}
  <div class="qm-nums">
    {@render one(t("modengine.turret_form.f_range"), t("modengine.turret_form.f_range_help"), def.range, shown?.range ?? 600, (v) => set("range", v))}
  </div>
  <div class="selects">
    <Select label={t("modengine.turret_form.takes")} items={targetItems} bind:value={() => def.targets ?? UNSET, (v) => set("targets", v || null)} />
    <Select label={t("modengine.turret_form.drawn")} items={layerItems} bind:value={() => def.layer ?? UNSET, (v) => set("layer", v || null)} />
    <Select label={t("modengine.turret_form.shows")} items={whenItems} bind:value={() => (def.when === "always" ? UNSET : (def.when ?? UNSET)), (v) => set("when", v || null)} />
  </div>
  <Checkbox label={t("modengine.turret_form.a_gun_on_it")} checked={!!def.gun} onCheckedChange={(c) => set("gun", c ? {} : null)} />
  {#if def.gun}
    {@const g = def.gun}
    <div class="gun selects">
      <Select label={t("modengine.turret_form.crew")} items={crewItems} bind:value={() => (g.crew === "gunner" ? UNSET : (g.crew ?? UNSET)), (v) => setGun("crew", v || null)} />
      <Checkbox label={t("modengine.turret_form.flamethrower")} checked={!!g.flame} onCheckedChange={(c) => setGun("flame", c ? {} : null)} />
    </div>
    <div class="qm-nums gun">
      {#if g.flame}
        {@const f = g.flame}
        {@render one(t("modengine.turret_form.f_reach"), t("modengine.turret_form.f_reach_help"), f.range, 300, (v) => setFlame("range", v))}
        {@render one(t("modengine.turret_form.f_cone"), t("modengine.turret_form.f_flame_cone_help"), f.cone, 20, (v) => setFlame("cone", v))}
        {@render one(t("modengine.turret_form.f_width"), t("modengine.turret_form.f_width_help"), f.width, 15, (v) => setFlame("width", v))}
        {@render one(t("modengine.turret_form.f_chance"), t("modengine.turret_form.f_chance_help"), f.chance, 35, (v) => setFlame("chance", v))}
      {:else}
        <label class="wide" title={t("modengine.turret_form.the_ordnance_each_shot_leaves")}><span>{t("modengine.turret_form.fires")}</span><Combo label={t("modengine.turret_form.fires")} value={g.fires ?? ""} items={offers(FIRES)} placeholder={t("modengine.turret_form.machine_gun")} onfocus={() => FIRES && readOffers(FIRES, "turrets")} onchange={(v) => setGun("fires", v.trim() || null)} /></label>
        {@render one(t("modengine.turret_form.f_cone"), t("modengine.turret_form.f_cone_help"), g.cone, 10, (v) => setGun("cone", v))}
        {@render one(t("modengine.turret_form.f_damage"), t("modengine.turret_form.f_damage_help"), g.damage, 100, (v) => setGun("damage", v))}
      {/if}
      {@render pair(t("modengine.turret_form.f_muzzle"), t("modengine.turret_form.f_muzzle_help"), g.muzzle, [0, 0], (v) => setGun("muzzle", v))}
      {@render pair(t("modengine.turret_form.f_burst"), t("modengine.turret_form.f_burst_help"), g.burst, null, (v) => setGun("burst", v ? [Math.max(1, Math.round(v[0])), Math.max(1, Math.round(v[1]))] : null))}
      {@render one(t("modengine.turret_form.f_between"), t("modengine.turret_form.f_between_help"), g.interval, null, (v) => setGun("interval", v))}
      {@render one(t("modengine.turret_form.f_reload"), t("modengine.turret_form.f_reload_help"), g.reload, null, (v) => setGun("reload", v))}
      {@render one(t("modengine.turret_form.f_rounds"), t("modengine.turret_form.f_rounds_help"), g.ammo, null, (v) => setGun("ammo", v === null ? null : Math.max(0, Math.round(v))))}
      <label class="wide" title={t("modengine.turret_form.the_game_sound_it_plays")}><span>{t("modengine.turret_form.sound")}</span><Combo label={t("modengine.turret_form.sound")} value={g.sound ?? ""} items={soundItems} placeholder={t("modengine.turret_form.the_game_s")} onchange={(v) => setGun("sound", v.trim() || null)} /></label>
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

  label.wide {
    grid-column: 1 / -1;
  }

  label.wide:has(input + input) {
    grid-template-columns: minmax(2.4em, max-content) repeat(2, minmax(3.5em, 1fr));
  }

  .selects {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(calc(var(--qm-text-13) * 9.8), 1fr));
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
