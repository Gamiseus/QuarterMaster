<script lang="ts">
  import { untrack } from "svelte";
  import { Badge, Button, Callout, ConfirmDialog, Dialog, EmptyState, Select } from "../../../components/ui";
  import type { SpriteItem, StructureZone } from "../../../lib/bindings";
  import { ZOOMS } from "../../../lib/engine/sprites";
  import { LEGEND, clone, colourOf, coverAt, coverBeside, fmt, placedZone, round, sight, zoneLabel, type State } from "../../../lib/engine/structures";
  import { engine, isDirty } from "../../../lib/stores/engine.svelte";
  import type { Ground } from "../../../lib/stores/sprites.svelte";
  import { sprites } from "../../../lib/stores/sprites.svelte";
  import { structures, type Tool } from "../../../lib/stores/structures.svelte";
  import SpritePicker from "../sprites/SpritePicker.svelte";
  import StructureCanvas from "./StructureCanvas.svelte";
  import ZoneCard from "./ZoneCard.svelte";

  interface Props {
    folder: string;
  }
  let { folder }: Props = $props();

  let canvas = $state<StructureCanvas | null>(null);
  let zoom = $state(1);
  let picking = $state(false);
  let building = $state<string | undefined>(undefined);
  let typed = $state("");
  let asking = $state<{ resolve: (go: boolean) => void } | null>(null);
  let confirmRemove = $state(false);

  $effect(() => {
    const f = folder;
    structures.load(f).catch(() => {});
  });

  // A structure asked for from elsewhere.
  $effect(() => {
    const key = structures.request;
    if (!key || structures.folder !== folder) return;
    untrack(() => {
      structures.request = null;
      void openKey(key);
    });
  });

  const list = $derived(structures.list);
  const opened = $derived(structures.opened);
  const profile = $derived(structures.profile);
  const projectName = $derived(sprites.shelves.find((s) => s.source === "workspace" && s.owner === folder)?.label ?? folder);
  const editedThere = $derived(engine.files.some((f) => f.path.toLowerCase() === "structures.toml" && isDirty(f)));
  const buildingItems = $derived((list?.buildings ?? []).map((b) => ({ value: b, label: b })));
  const whatLabel = $derived(
    opened?.what === "building"
      ? "A building of the game: its floor picture, with the floors the game lays under it."
      : opened?.what === "game_image"
        ? "An image of the game: a map object, a ruin or a wreck."
        : opened?.what === "mod_file"
          ? "A picture of this mod."
          : opened?.what === "other_mod_file"
            ? "A picture of another mod."
            : "",
  );

  /** Unsaved changes are settled before another structure replaces them. */
  function settle(): Promise<boolean> {
    if (!structures.dirty) return Promise.resolve(true);
    asking?.resolve(false);
    return new Promise((resolve) => {
      asking = {
        resolve: (go) => {
          asking = null;
          resolve(go);
        },
      };
    });
  }

  async function openKey(key: string) {
    const k = key.trim();
    if (!k || !(await settle())) return;
    await structures.open(k);
  }

  async function openImage(item: SpriteItem) {
    if (!(await settle())) return;
    await structures.openImage(item.sprite).catch(() => {});
  }

  async function close() {
    if (!(await settle())) return;
    structures.opened = null;
    structures.profile = null;
    structures.saved = null;
    structures.selected = null;
  }

  async function save(): Promise<boolean> {
    if (editedThere) return false;
    return structures.save();
  }

  function openFile() {
    engine.view = "files";
    void engine.open("structures.toml").catch(() => {});
  }

  // ---- Zones ----

  function setZone(i: number, z: StructureZone) {
    if (!profile) return;
    structures.set({ ...profile, zones: profile.zones.map((q, n) => (n === i ? z : q)) });
  }

  function moveZone(i: number, dir: -1 | 1) {
    if (!profile) return;
    const j = i + dir;
    if (j < 0 || j >= profile.zones.length) return;
    const zones = [...profile.zones];
    [zones[i], zones[j]] = [zones[j], zones[i]];
    structures.set({ ...profile, zones });
    structures.selected = j;
  }

  function duplicateZone(i: number) {
    if (!profile) return;
    const z = clone(profile.zones[i]);
    const copy = { ...z, origin: null, name: z.name ? `${z.name} copy` : null, points: z.points.map(([x, y]) => [x + 10, y + 10] as [number, number]) };
    const zones = [...profile.zones.slice(0, i + 1), copy, ...profile.zones.slice(i + 1)];
    structures.set({ ...profile, zones });
    structures.selected = i + 1;
  }

  /** The object at `i`, then a strip of cover along each long side of it. */
  function coverBesideZone(i: number) {
    if (!profile) return;
    const [object, ...strips] = coverBeside(profile.zones[i]);
    const zones = [...profile.zones.slice(0, i), object, ...strips, ...profile.zones.slice(i + 1)];
    structures.set({ ...profile, zones });
    structures.selected = i + 1;
  }

  function deleteZone(i: number) {
    if (!profile) return;
    structures.set({ ...profile, zones: profile.zones.filter((_, n) => n !== i) });
    structures.selected = null;
  }

  function setFloor(which: "floor_standing" | "floor_fortified", input: HTMLInputElement) {
    if (!profile) return;
    const v = input.value.trim();
    if (v === "") {
      structures.set({ ...profile, [which]: null });
      return;
    }
    const n = Number(v);
    if (!Number.isFinite(n) || n < 0 || n > 100) {
      const now = profile[which];
      input.value = now === null ? "" : fmt(now);
      return;
    }
    structures.set({ ...profile, [which]: round(n) });
  }

  // ---- The test ----

  const size = $derived(structures.building ? 10 : structures.size);
  const result = $derived.by(() => {
    const p = profile;
    const a = structures.shooter;
    const b = structures.soldier;
    if (!p || !a || !b) return null;
    const placedProfile = { ...p, zones: p.zones.map((z) => placedZone(z, structures.turn, size)) };
    const s = sight(placedProfile.zones, structures.state, a, b);
    const c = coverAt(placedProfile, structures.building ? (opened?.floors ?? []) : [], structures.state, b, a, structures.penetration);
    return { s, c };
  });

  function setPen(input: HTMLInputElement) {
    const n = Number(input.value);
    if (!Number.isFinite(n)) {
      input.value = String(structures.penetration);
      return;
    }
    structures.penetration = round(n);
  }

  function setTurn(input: HTMLInputElement) {
    const n = Number(input.value);
    if (!Number.isFinite(n)) {
      input.value = fmt(structures.turn);
      return;
    }
    structures.turn = round(((n % 360) + 360) % 360);
  }

  function setSize(input: HTMLInputElement) {
    const n = Number(input.value);
    if (!Number.isFinite(n) || n <= 0) {
      input.value = fmt(structures.size);
      return;
    }
    structures.size = round(n);
  }

  function onkeydown(e: KeyboardEvent) {
    const typing = (e.target instanceof HTMLInputElement && e.target.type !== "checkbox") || e.target instanceof HTMLTextAreaElement;
    if (typing || !(e.ctrlKey || e.metaKey)) return;
    const k = e.key.toLowerCase();
    if (k === "z" && !e.shiftKey) {
      structures.undo();
      e.preventDefault();
    } else if (k === "y" || (k === "z" && e.shiftKey)) {
      structures.redo();
      e.preventDefault();
    } else if (k === "s" && structures.dirty) {
      void save();
      e.preventDefault();
    }
  }

  const tools: { value: Tool; label: string; title: string }[] = [
    { value: "select", label: "Select", title: "Pick a zone to move it or drag its handles. Delete removes it; arrow keys move it." },
    { value: "line", label: "Line", title: "Drag from one end to the other: a wall, a window, a door." },
    { value: "box", label: "Box", title: "Drag from corner to corner." },
    { value: "circle", label: "Circle", title: "Drag from the middle out." },
    { value: "poly", label: "Polygon", title: "Click each corner; click the first again, double-click or press Enter to close it." },
    { value: "test", label: "Test", title: "Drag from a shooter to a soldier: sight and the soldier's cover, as the game rolls it." },
  ];
  const stateItems: { value: State; label: string }[] = [
    { value: "standing", label: "Standing" },
    { value: "fortified", label: "Fortified" },
    { value: "destroyed", label: "Destroyed" },
  ];
  const grounds: { value: Ground; label: string }[] = [
    { value: "checker", label: "Checks" },
    { value: "dark", label: "Dark" },
    { value: "light", label: "Light" },
  ];
  const zoomText = $derived(`${Math.round(zoom * 100)}%`);
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="structures" {onkeydown}>
  <section class="controls" aria-label="Structures">
    <div class="scroll">
      <h2 class="qm-stencil head">Structures of {projectName}</h2>
      {#if !opened}
        <p class="qm-muted intro">
          Walls, windows, doors and cover zones for a building, a map object or a picture of a mod, drawn on its picture and saved into the mod's structures.toml. The game uses them when a loaded mod has the profile.
        </p>
        {#if list?.problem}
          <Callout tone="warn">structures.toml has a mistake: {list.problem}</Callout>
        {/if}
        <section class="card" aria-label="In this mod">
          <h3 class="title">In this mod</h3>
          {#if list && list.entries.length}
            <ul class="entries">
              {#each list.entries as e (e.key)}
                <li>
                  <button type="button" class="entry" onclick={() => void openKey(e.key)}>
                    <span class="mono key">{e.key}</span>
                    <span class="qm-muted small">{e.zones} zone{e.zones === 1 ? "" : "s"}</span>
                    {#if e.problem}<Badge tone="warn">Can't be read</Badge>{/if}
                  </button>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="qm-muted small">{list?.exists ? "structures.toml has no profiles yet." : "No structures.toml yet; saving a profile makes one."}</p>
          {/if}
        </section>
        <section class="card" aria-label="Open a structure">
          <h3 class="title">Open</h3>
          {#if buildingItems.length}
            <div class="row">
              <div class="grow"><Select label="A building of the game" items={buildingItems} bind:value={building} placeholder="Choose a building" /></div>
              <Button size="sm" disabled={!building} onclick={() => building && void openKey(building)}>Open</Button>
            </div>
          {:else}
            <p class="qm-muted small">The game's buildings show once its files are read (Settings, Paths).</p>
          {/if}
          <Button onclick={() => (picking = true)}>Pick an image</Button>
          <form
            class="row"
            onsubmit={(e) => {
              e.preventDefault();
              void openKey(typed);
            }}
          >
            <label class="field grow"><span class="small qm-muted">Or its name</span><input type="text" bind:value={typed} placeholder="church, sandBags, art/hut.png" aria-label="Structure name" /></label>
            <Button size="sm" type="submit" disabled={!typed.trim()}>Open</Button>
          </form>
        </section>
        {#if structures.error}
          <Callout tone="warn">{structures.error}</Callout>
        {/if}
      {:else if profile}
        <section class="card" aria-label="Structure">
          <div class="row spread">
            <h3 class="title mono key" title={opened.key}>{opened.key}</h3>
            <Button size="sm" variant="ghost" onclick={() => void close()}>Open another</Button>
          </div>
          <p class="qm-muted small">{whatLabel}{opened.saved ? "" : " Not in structures.toml yet."}</p>
          {#if opened.note}<Callout tone="info">{opened.note}</Callout>{/if}
          {#if opened.problem}<Callout tone="warn">The saved profile can't be read ({opened.problem}). Saving replaces it.</Callout>{/if}
          {#if opened.destroyed_key}
            <p class="qm-muted small">Destroyed, it leaves <span class="mono">{opened.destroyed_key}</span>: a profile of that wins over the zones here that hold while destroyed.</p>
          {/if}
        </section>

        {#if structures.building}
          <section class="card" aria-label="Floor cover">
            <h3 class="title">Floor cover</h3>
            <p class="qm-muted small">The cover of the building's floors, where no zone decides. Empty: the game's (its floors' own; 75 fortified).</p>
            <div class="nums">
              <label><span>Standing</span><input type="number" min="0" max="100" step="1" value={profile.floor_standing === null ? "" : fmt(profile.floor_standing)} placeholder="game's" onchange={(e) => setFloor("floor_standing", e.currentTarget)} aria-label="Floor cover standing" /></label>
              <label><span>Fortified</span><input type="number" min="0" max="100" step="1" value={profile.floor_fortified === null ? "" : fmt(profile.floor_fortified)} placeholder="75" onchange={(e) => setFloor("floor_fortified", e.currentTarget)} aria-label="Floor cover fortified" /></label>
            </div>
          </section>
        {/if}

        <section class="card" aria-label="Zones">
          <h3 class="title">Zones</h3>
          {#if profile.zones.length}
            <p class="qm-muted small">In order: the first that holds a soldier decides the soldier's cover.</p>
            <ul class="zones">
              {#each profile.zones as z, i (i)}
                <li>
                  <button type="button" class="zone-row" aria-pressed={structures.selected === i} onclick={() => (structures.selected = structures.selected === i ? null : i)}>
                    <span class="swatch" style:background={colourOf(z)} aria-hidden="true"></span>
                    <span class="zname">{zoneLabel(z, i)}</span>
                    {#if (z.cover ?? 0) > 0}<span class="qm-muted small">{fmt(z.cover ?? 0)}</span>{/if}
                  </button>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="qm-muted small">None yet. Draw one with Line, Box, Circle or Polygon above the picture.</p>
          {/if}
        </section>

        {#if structures.zone && structures.selected !== null}
          {@const i = structures.selected}
          <ZoneCard
            zone={structures.zone}
            index={i}
            count={profile.zones.length}
            onchange={(z) => setZone(i, z)}
            onmove={(d) => moveZone(i, d)}
            onduplicate={() => duplicateZone(i)}
            oncoverbeside={() => coverBesideZone(i)}
            ondelete={() => deleteZone(i)}
          />
        {/if}

        <section class="card" aria-label="Test">
          <h3 class="title">Test</h3>
          <div class="nums">
            <label title="The shooter's weapon penetration, as the game's weapons have it."><span>Penetration</span><input type="number" step="1" value={structures.penetration} onchange={(e) => setPen(e.currentTarget)} aria-label="Penetration" /></label>
          </div>
          {#if result}
            <p class="small" role="status">
              Sight: {#if result.s.blockedBy === null}<strong class="ok">passes</strong>{:else}<strong class="bad">blocked</strong> by {zoneLabel(profile.zones[result.s.blockedBy], result.s.blockedBy)}{/if}.
            </p>
            <p class="small" role="status">
              {#if result.c.zone !== null}
                Cover {fmt(result.c.cover)} from {zoneLabel(profile.zones[result.c.zone], result.c.zone)}{result.c.resist > 0 ? `, penetration ${fmt(result.c.penetration)} after its resist` : ""}:
              {:else if result.c.floor !== null}
                Cover {fmt(result.c.cover)} from the floor:
              {:else}
                No cover where the soldier stands:
              {/if}
              <strong>{Math.round(result.c.chance * 100)}%</strong> of hits stopped.
            </p>
            {#if result.c.facingAway.length}
              <p class="qm-muted small">{result.c.facingAway.map((n) => zoneLabel(profile.zones[n], n)).join(", ")} covers only against shooters on its other side.</p>
            {/if}
            <Button
              size="sm"
              variant="ghost"
              onclick={() => {
                structures.shooter = null;
                structures.soldier = null;
              }}>Clear</Button
            >
          {:else}
            <p class="qm-muted small">With Test, drag from a shooter to a soldier on the picture.</p>
          {/if}
        </section>

        <div class="row">
          <Button size="sm" variant="ghost" disabled={structures.undoSize === 0} onclick={() => structures.undo()}>Undo</Button>
          <Button size="sm" variant="ghost" disabled={structures.redoSize === 0} onclick={() => structures.redo()}>Redo</Button>
        </div>
      {/if}
    </div>

    {#if opened && profile}
      <section class="savebar" aria-label="Save">
        <div class="row wrap">
          <Button variant="primary" disabled={!structures.dirty || structures.saving || editedThere} aria-busy={structures.saving} onclick={() => void save()}>
            {structures.saving ? "Saving..." : "Save to mod"}
          </Button>
          {#if structures.dirty}
            <Button variant="ghost" title="Back to the profile as saved." onclick={() => structures.discard()}>Revert</Button>
            <Badge tone="warn">Not saved</Badge>
          {:else if opened.saved}
            <Button variant="ghost" disabled={structures.saving || editedThere} title="Take this profile out of structures.toml." onclick={() => (confirmRemove = true)}>Remove from mod</Button>
          {/if}
        </div>
        {#if editedThere}
          <p class="note small" role="status">
            structures.toml has changes not saved in the Files view. Save or undo them there first, so neither overwrites the other.
            <button type="button" class="link" onclick={openFile}>Open it</button>
          </p>
        {:else if structures.lastSaved}
          <p class="saved small" role="status">{structures.lastSaved.message}</p>
          {#each structures.lastSaved.warnings as w (w)}
            <p class="note small">{w}</p>
          {/each}
          {#if structures.lastSaved.written}
            <details class="lines">
              <summary class="small">The lines in structures.toml</summary>
              <pre class="written">{structures.lastSaved.written}</pre>
            </details>
          {/if}
        {:else}
          <p class="qm-muted small">Into structures.toml, keeping its comments.</p>
        {/if}
      </section>
    {/if}
  </section>

  <section class="view" aria-label="Picture">
    {#if opened}
      <div class="bar">
        <div class="seg" role="group" aria-label="Tool">
          {#each tools as t (t.value)}
            <button type="button" title={t.title} aria-pressed={structures.tool === t.value} onclick={() => (structures.tool = t.value)}>{t.label}</button>
          {/each}
        </div>
        <div class="row" role="group" aria-label="Zoom">
          <Button size="sm" variant="ghost" aria-label="Zoom out" disabled={zoom <= ZOOMS[0]} onclick={() => canvas?.zoomBy(-1)}>-</Button>
          <span class="zoom small" aria-live="polite">{zoomText}</span>
          <Button size="sm" variant="ghost" aria-label="Zoom in" disabled={zoom >= ZOOMS[ZOOMS.length - 1]} onclick={() => canvas?.zoomBy(1)}>+</Button>
          <Button size="sm" variant="ghost" onclick={() => canvas?.fit()}>Fit</Button>
          <Button size="sm" variant="ghost" onclick={() => canvas?.zoomTo(1)}>Game size</Button>
        </div>
      </div>
      <div class="bar">
        <div class="seg" role="group" aria-label="State">
          {#each stateItems as s (s.value)}
            <button type="button" aria-pressed={structures.state === s.value} onclick={() => (structures.state = s.value)}>{s.label}</button>
          {/each}
        </div>
        <label class="inline small" title="Turn the preview, as the object can be turned on the map. The zones turn with it.">Turn <input type="number" step="15" value={fmt(structures.turn)} onchange={(e) => setTurn(e.currentTarget)} aria-label="Preview turn in degrees" /></label>
        {#if !structures.building}
          <label class="inline small" title="The size the object is drawn at on the map: 10 is the picture's own.">Size <input type="number" step="1" min="1" value={fmt(structures.size)} onchange={(e) => setSize(e.currentTarget)} aria-label="Preview size" /></label>
        {:else}
          <button type="button" class="toggle" aria-pressed={structures.showFloors} title="The floor areas the game lays for the building, with their cover." onclick={() => (structures.showFloors = !structures.showFloors)}>Floors</button>
        {/if}
        <button type="button" class="toggle" aria-pressed={structures.showImage} onclick={() => (structures.showImage = !structures.showImage)}>Picture</button>
        <div class="seg" role="group" aria-label="Background">
          {#each grounds as g (g.value)}
            <button type="button" aria-pressed={structures.ground === g.value} onclick={() => (structures.ground = g.value)}>{g.label}</button>
          {/each}
        </div>
      </div>
      <div class="legend small" aria-label="Legend">
        {#each LEGEND as l (l.label)}
          <span class="item"><span class="swatch" style:background={l.colour} aria-hidden="true"></span>{l.label}</span>
        {/each}
      </div>
      <StructureCanvas bind:this={canvas} bind:zoom />
      <p id="structure-canvas-help" class="qm-muted small help">
        Zones snap to the picture's edges and other zones' corners (Alt: no snapping). Faint zones don't hold in the state shown. The dashed box is the cover area the game lays for the selected zone. Scroll to zoom; drag the background to look around.
      </p>
    {:else}
      <div class="empty">
        <EmptyState title="No structure open" body="Open a building, a map object or a picture on the left." />
      </div>
      <p id="structure-canvas-help" hidden></p>
    {/if}
  </section>
</div>

<SpritePicker bind:open={picking} mode="other" {folder} onpick={(item) => void openImage(item)} />

<Dialog
  bind:open={() => asking !== null, (v) => !v && asking?.resolve(false)}
  title="Save the profile first?"
  description={`The profile of ${structures.opened?.key ?? "this structure"} is not saved.`}
>
  {#snippet footer()}
    <Button variant="ghost" onclick={() => asking?.resolve(false)}>Cancel</Button>
    <Button
      onclick={() => {
        if (structures.saved) structures.profile = clone(structures.saved);
        asking?.resolve(true);
      }}>Don't save</Button
    >
    <Button variant="primary" data-autofocus="" disabled={editedThere} onclick={async () => asking?.resolve(await save())}>Save</Button>
  {/snippet}
</Dialog>

<ConfirmDialog
  bind:open={confirmRemove}
  title="Remove the profile?"
  body={`[${structures.opened?.key ?? ""}] comes out of structures.toml, with its comments.`}
  confirmLabel="Remove"
  onconfirm={() => void structures.remove()}
/>

<style>
  .structures {
    display: grid;
    flex: 1;
    grid-template-columns: minmax(15rem, 19rem) minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    gap: var(--qm-space-4);
    min-height: 0;
  }

  .controls {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .scroll {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--qm-space-3);
    min-height: 0;
    padding-right: var(--qm-space-2);
    padding-bottom: var(--qm-space-3);
    overflow-y: auto;
  }

  .savebar {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: var(--qm-space-1);
    padding-top: var(--qm-space-3);
    border-top: 1px solid var(--qm-border);
  }

  .savebar p {
    margin: 0;
  }

  .head {
    margin: 0;
    font-size: var(--qm-text-16);
  }

  .intro {
    margin: 0;
    font-size: var(--qm-text-13);
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    padding-bottom: var(--qm-space-3);
    border-bottom: 1px solid var(--qm-border);
  }

  .card p {
    margin: 0;
  }

  .title {
    margin: 0;
    font-family: var(--qm-font-stencil);
    font-size: var(--qm-text-13);
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  .title.key {
    overflow: hidden;
    font-family: var(--qm-font-mono);
    letter-spacing: 0;
    text-overflow: ellipsis;
    text-transform: none;
    white-space: nowrap;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .row.spread {
    justify-content: space-between;
    min-width: 0;
  }

  .wrap {
    flex-wrap: wrap;
  }

  .grow {
    flex: 1;
    min-width: 0;
  }

  form.row {
    align-items: flex-end;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .small {
    font-size: var(--qm-text-12);
  }

  .mono {
    font-family: var(--qm-font-mono);
  }

  input {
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

  .entries,
  .zones {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .entry,
  .zone-row {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    width: 100%;
    padding: 3px var(--qm-space-2);
    border: 1px solid transparent;
    border-radius: var(--qm-radius-sm);
    background: none;
    color: var(--qm-text);
    font: inherit;
    font-size: var(--qm-text-12);
    text-align: left;
    cursor: pointer;
  }

  .entry:hover,
  .zone-row:hover {
    background: var(--qm-surface-raised);
  }

  .zone-row[aria-pressed="true"] {
    border-color: var(--qm-accent);
    background: color-mix(in srgb, var(--qm-accent) 14%, transparent);
  }

  .entry .key,
  .zname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .swatch {
    flex: none;
    width: 12px;
    height: 12px;
    border-radius: 2px;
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

  .nums label span {
    flex: none;
    color: var(--qm-text-muted);
  }

  .nums input {
    flex: 1;
    width: 100%;
  }

  .ok {
    color: var(--qm-ok);
  }

  .bad {
    color: var(--qm-danger, #e5534b);
  }

  .note {
    color: var(--qm-text-muted);
  }

  .saved {
    color: var(--qm-ok);
  }

  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--qm-accent-text);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }

  .lines summary {
    color: var(--qm-text-muted);
    cursor: pointer;
  }

  .written {
    margin: var(--qm-space-2) 0 0;
    padding: var(--qm-space-2);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-surface-raised);
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .view {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    min-width: 0;
    min-height: 0;
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2) var(--qm-space-3);
  }

  .zoom {
    min-width: 3.2rem;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }

  .seg {
    display: inline-flex;
    flex-wrap: wrap;
    border: 1px solid var(--qm-border-strong);
    border-radius: var(--qm-radius-sm);
    overflow: hidden;
  }

  .seg button,
  .toggle {
    padding: 2px var(--qm-space-2);
    border: 0;
    background: none;
    color: var(--qm-text-muted);
    font: inherit;
    font-size: var(--qm-text-12);
    cursor: pointer;
  }

  .toggle {
    border: 1px solid var(--qm-border-strong);
    border-radius: var(--qm-radius-sm);
  }

  .seg button[aria-pressed="true"],
  .toggle[aria-pressed="true"] {
    background: color-mix(in srgb, var(--qm-accent) 18%, transparent);
    color: var(--qm-text);
  }

  .inline {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-1);
    color: var(--qm-text-muted);
  }

  .inline input {
    width: 4.2rem;
  }

  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-1) var(--qm-space-3);
    color: var(--qm-text-muted);
  }

  .legend .item {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .help {
    flex: none;
    margin: 0;
  }

  .empty {
    display: flex;
    flex: 1;
    align-items: flex-start;
    justify-content: center;
    padding-top: var(--qm-space-6);
    border: 1px dashed var(--qm-border);
    border-radius: var(--qm-radius-sm);
  }
</style>
