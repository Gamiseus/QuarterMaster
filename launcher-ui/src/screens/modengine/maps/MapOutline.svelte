<script lang="ts">
  import { tick } from "svelte";
  import { t } from "../../../lib/i18n.svelte";
  import { Button, Menu } from "../../../components/ui";
  import { IconChevronDown } from "../../../components/icons";
  import { ENTRY_LISTS, groupColour, groupTree, memberLabel, setsOf, sharesOf, slotKind, summaryOf, type Json, type Path } from "../../../lib/engine/mapedit";
  import { carriedBy } from "../../../lib/engine/maparea";
  import { mapEdits } from "../../../lib/stores/mapedits.svelte";
  import NameDialog from "../../profiles/NameDialog.svelte";
  import { DROP, pull, pullable, type Dropped } from "./pull.svelte";

  let { onadded }: { onadded: () => void } = $props();

  const tree = $derived(groupTree(mapEdits.doc));
  const fixed = $derived(Array.isArray(mapEdits.doc.fixed) ? mapEdits.doc.fixed : []);
  const selKey = $derived(mapEdits.sel.join("/"));
  let list = $state<HTMLElement | null>(null);
  /** The group a pulled piece would join. */
  const over = $derived(pull.now && "piece" in pull.now.what ? pull.now.over?.closest<HTMLElement>("[data-group]")?.dataset.group : undefined);
  /** The name asked for: that of the group or area picked. */
  let naming = $state<string | null>(null);
  let refused = $state("");

  const on = (p: Path) => p.join("/") === selKey;
  const entries = (list: string) => {
    const v = mapEdits.doc[list];
    return Array.isArray(v) ? v : [];
  };
  const ENTRY_TITLES: Record<string, string> = {
    roads: "modengine.maps_editor.entries_roads",
    buildings: "modengine.maps_editor.entries_buildings",
    objects: "modengine.maps_editor.entries_objects",
  };
  /** The hand placements by set: those in none first, then each set in the order first used. */
  const bySet = $derived.by(() => {
    const out: { set: string; rows: { f: Json; i: number }[] }[] = [{ set: "", rows: [] }];
    for (const s of setsOf(mapEdits.doc)) out.push({ set: s, rows: [] });
    fixed.forEach((f, i) => {
      const s = f !== null && typeof f === "object" && !Array.isArray(f) && typeof f.set === "string" ? f.set : "";
      (out.find((x) => x.set === s) ?? out[0]).rows.push({ f, i });
    });
    return out.filter((x) => x.rows.length > 0);
  });
  const placedLabel = (f: Json, i: number) =>
    slotKind(f) === "group" && f !== null && typeof f === "object" && !Array.isArray(f) ? t("modengine.maps_editor.slot_of", { group: String(f.group) }) : memberLabel(f, i);
  const areas = $derived(Array.isArray(mapEdits.doc.areas) ? mapEdits.doc.areas : []);
  const areaLabel = (a: Json, i: number) => {
    const o = a !== null && typeof a === "object" && !Array.isArray(a) ? a : {};
    return typeof o.name === "string" && o.name ? o.name : typeof o.kind === "string" ? o.kind : t("modengine.maps_editor.area_n", { n: i + 1 });
  };
  const areaKind = (a: Json) => (a !== null && typeof a === "object" && !Array.isArray(a) ? carriedBy(a)[0] : undefined);
  const CARRIES: Record<string, string> = {
    zone: "modengine.maps_editor.carries_zone",
    objective: "modengine.maps_editor.carries_objective",
    garrison: "modengine.maps_editor.carries_garrison",
    spawns: "modengine.maps_editor.carries_spawns",
  };
  const members = (spec: { [k: string]: Json }) => (Array.isArray(spec.members) ? spec.members : []);

  const rowsNow = () => [...(list?.querySelectorAll<HTMLButtonElement>("button.row") ?? [])];

  /** One tab stop for the outline: the arrows, Home and End move along its rows and pick them; F2
   * and Delete work on the one they are at. */
  function keys(e: KeyboardEvent) {
    const rows = rowsNow();
    const i = rows.indexOf(document.activeElement as HTMLButtonElement);
    if (i >= 0 && (e.key === "F2" || e.key === "Delete")) {
      e.preventDefault();
      e.stopPropagation();
      if (e.repeat) return;
      rows[i].click();
      if (e.key === "F2") rename();
      else void remove(i);
      return;
    }
    const next = e.key === "ArrowDown" ? i + 1 : e.key === "ArrowUp" ? i - 1 : e.key === "Home" ? 0 : e.key === "End" ? rows.length - 1 : null;
    if (next === null || i < 0) return;
    e.preventDefault();
    const to = rows[Math.max(0, Math.min(rows.length - 1, next))];
    to.click();
    to.focus();
  }

  /** Takes out what is picked; the row now in its place is next. */
  async function remove(i: number) {
    if (mapEdits.sel.length === 0) return;
    mapEdits.removeSelected();
    await tick();
    const rows = rowsNow();
    const next = rows[Math.min(i, rows.length - 1)];
    next?.click();
    next?.focus();
  }

  function rename() {
    refused = "";
    const path = mapEdits.sel;
    if (mapEdits.kind === "group") naming = String(path[path.length - 1]);
    else if (mapEdits.kind === "area") naming = areaLabel(areas[Number(path[1])], Number(path[1]));
  }

  function named(name: string) {
    if (mapEdits.kind === "area") mapEdits.set([...mapEdits.sel, "name"], name);
    else {
      const why = mapEdits.renameGroup(name);
      refused = why === "name" ? t("modengine.maps_editor.name_rule") : why === "taken" ? t("modengine.maps_editor.name_taken") : "";
      // The dialog stays open.
      if (why) throw new Error(refused);
    }
  }

  /** The keys go back to the row, which is another one after a rename, once the dialog has let go of them. */
  function doneNaming() {
    naming = null;
    setTimeout(() => rowsNow().find((r) => r.ariaCurrent === "true")?.focus(), 50);
  }

  // A piece pulled onto a group joins it.
  function dropped(e: Event) {
    const { what } = (e as CustomEvent<Dropped>).detail;
    const key = (e.target as Element).closest<HTMLElement>("[data-group]")?.dataset.group;
    const to = tree.find((n) => n.path.join("/") === key);
    if (!to || !("piece" in what)) return;
    const at = what.piece.indexOf(":");
    if (at > 0) mapEdits.addMember(what.piece.slice(0, at), what.piece.slice(at + 1), to.path);
  }
  $effect(() => {
    const el = list;
    if (!el) return;
    el.addEventListener(DROP, dropped);
    return () => el.removeEventListener(DROP, dropped);
  });
</script>

<div class="outline">
  <div class="tools">
    <Button size="sm" variant="ghost" title={t("modengine.maps_editor.add_group_title")} onclick={() => (mapEdits.addGroup(false), onadded())}>{t("modengine.maps_editor.add_group")}</Button>
    <Button size="sm" variant="ghost" title={t("modengine.maps_editor.add_child_title")} onclick={() => (mapEdits.addGroup(true), onadded())} disabled={!mapEdits.groupPath}>{t("modengine.maps_editor.add_child")}</Button>
    <Menu
      items={[
        { label: t("modengine.maps_editor.add_area"), description: t("modengine.maps_editor.add_area_text"), onselect: () => (mapEdits.drawing = true) },
        { label: t("modengine.maps_editor.add_road"), description: t("modengine.maps_editor.add_road_text"), onselect: () => mapEdits.addEntry("roads") },
        { label: t("modengine.maps_editor.add_buildings"), description: t("modengine.maps_editor.add_buildings_text"), onselect: () => mapEdits.addEntry("buildings") },
        { label: t("modengine.maps_editor.add_objects"), description: t("modengine.maps_editor.add_objects_text"), onselect: () => mapEdits.addEntry("objects") },
      ]}
    >
      {#snippet trigger({ props })}
        <Button {...props} size="sm" variant="ghost">{t("modengine.maps_editor.add_more")} <IconChevronDown /></Button>
      {/snippet}
    </Menu>
    <Button size="sm" variant="ghost" title={t("modengine.maps_editor.duplicate_title")} onclick={() => mapEdits.duplicateGroup()} disabled={mapEdits.kind !== "group"}>{t("modengine.outline.duplicate")}</Button>
    <Button size="sm" variant="ghost" title={t("modengine.maps_editor.remove_title")} onclick={() => mapEdits.removeSelected()} disabled={mapEdits.sel.length === 0}>{t("modengine.maps_editor.remove")}</Button>
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <ul class="tree" bind:this={list} aria-label={t("modengine.maps_editor.tree")} aria-describedby="maps-outline-keys" onkeydown={keys}>
    <li>
      <button type="button" class="row type" tabindex={selKey === "" ? 0 : -1} aria-current={selKey === "" ? "true" : undefined} onclick={() => (mapEdits.sel = [])}>{mapEdits.key}</button>
    </li>
    <!-- The map type's own roads, buildings and objects: each entry picked as a group is. -->
    {#each ENTRY_LISTS as list (list)}
      {#if entries(list).length > 0}
        <li class="heading" aria-hidden="true">{t(ENTRY_TITLES[list])}</li>
        {#each entries(list) as e, i (i)}
          <li>
            <button type="button" class="row entry" tabindex={on([list, i]) ? 0 : -1} aria-current={on([list, i]) ? "true" : undefined} onclick={() => (mapEdits.sel = [list, i])}>
              <span class="qm-visually-hidden">{t(ENTRY_TITLES[list])}</span>
              <span class="label">{summaryOf(e) || t("modengine.maps_editor.item_empty")}</span>
            </button>
          </li>
        {/each}
      {/if}
    {/each}
    {#if tree.length > 0}<li class="heading" aria-hidden="true">{t("modengine.maps_editor.groups_heading")}</li>{/if}
    {#each tree as n (n.path.join("/"))}
      {@const key = n.path.join("/")}
      <li style:--depth={n.depth}>
        <button
          type="button"
          class="row group"
          class:over={over === key}
          data-group={key}
          data-takes="piece"
          title={t("modengine.maps_editor.group_drag_title")}
          use:pullable={() => ({ what: { group: n.name }, label: n.name })}
          tabindex={on(n.path) ? 0 : -1}
          aria-current={on(n.path) ? "true" : undefined}
          onclick={() => (mapEdits.sel = n.path)}
        >
          <span class="dot" style:background={groupColour(n.name)} aria-hidden="true"></span>
          <span class="label">{n.name}</span>
          {#if typeof n.spec.count === "number"}<span class="meta" aria-hidden="true">{n.spec.count}</span>{/if}
        </button>
        {#if members(n.spec).length > 0}
          <ul>
            {#each members(n.spec) as m, i (i)}
              {@const shares = sharesOf(n.spec.members)}
              <li>
                <button type="button" class="row member" tabindex={on([...n.path, "members", i]) ? 0 : -1} aria-current={on([...n.path, "members", i]) ? "true" : undefined} onclick={() => (mapEdits.sel = [...n.path, "members", i])}>
                  <span class="label">{memberLabel(m, i)}</span>
                  {#if shares.length > 1}<span class="meta" title={t("modengine.maps_editor.share_title")}>{Math.round(shares[i])}%</span>{/if}
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </li>
    {/each}
    {#if areas.length > 0}
      <li class="heading" aria-hidden="true">{t("modengine.maps_editor.areas_heading")}</li>
      {#each areas as a, i (i)}
        {@const what = areaKind(a)}
        <li>
          <button type="button" class="row entry" tabindex={on(["areas", i]) ? 0 : -1} aria-current={on(["areas", i]) ? "true" : undefined} onclick={() => (mapEdits.sel = ["areas", i])}>
            <span class="qm-visually-hidden">{t("modengine.maps_editor.area")}</span>
            <span class="label">{areaLabel(a, i)}</span>
            {#if what}<span class="meta">{t(CARRIES[what])}</span>{/if}
          </button>
        </li>
      {/each}
    {/if}
    {#if fixed.length > 0}
      <li class="heading" aria-hidden="true">{t("modengine.maps_editor.fixed_pieces")}</li>
      {#each bySet as s (s.set)}
        {#if s.set}<li class="set" aria-hidden="true">{s.set}</li>{/if}
        {#each s.rows as { f, i } (i)}
          <li style:--depth={s.set ? 1 : 0}>
            <button type="button" class="row member" class:slot={slotKind(f) === "group"} tabindex={on(["fixed", i]) ? 0 : -1} aria-current={on(["fixed", i]) ? "true" : undefined} onclick={() => (mapEdits.sel = ["fixed", i])}>
              <span class="qm-visually-hidden">{t("modengine.maps_editor.fixed", { n: i + 1 })}{s.set ? ` ${t("modengine.maps_editor.in_set", { set: s.set })}` : ""}</span>
              <span class="label">{placedLabel(f, i)}</span>
              <span class="meta" aria-hidden="true">{i + 1}</span>
            </button>
          </li>
        {/each}
      {/each}
    {/if}
  </ul>
  <p id="maps-outline-keys" class="qm-visually-hidden">{t("modengine.maps_editor.tree_keys")} {t("modengine.maps_editor.outline_keys")}</p>
</div>

<NameDialog bind:open={() => naming !== null, (v) => !v && doneNaming()} title={t("common.rename")} label={t("modengine.maps_editor.name")} initial={naming ?? ""} submitLabel={t("common.rename")} onsubmit={named}>
  {#if refused}<p class="refused" role="alert">{refused}</p>{/if}
</NameDialog>

<style>
  .refused {
    margin: 0;
    color: var(--qm-danger);
    font-size: var(--qm-text-12);
  }

  .outline {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-1);
    padding-bottom: var(--qm-space-1);
    border-bottom: 1px solid var(--qm-border);
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .tree {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: var(--qm-space-1) 0;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    width: 100%;
    min-height: calc(var(--qm-text-13) * 2);
    padding: 0 var(--qm-space-2) 0 calc(var(--qm-space-2) + var(--depth, 0) * calc(var(--qm-text-13) * 1.1));
    border: 1px solid transparent;
    border-radius: var(--qm-radius-sm);
    background: none;
    color: inherit;
    font: inherit;
    font-size: var(--qm-text-13);
    text-align: left;
    cursor: pointer;
  }

  .row:hover {
    background: var(--qm-raised);
  }

  .row[aria-current="true"] {
    border-color: var(--qm-accent);
    background: var(--qm-raised);
  }

  .row.over {
    border-style: dashed;
    border-color: var(--qm-accent);
  }

  .row.type {
    font-weight: 600;
  }

  .row.member {
    padding-left: calc(var(--qm-space-2) + (var(--depth, 0) + 1) * calc(var(--qm-text-13) * 1.1) + calc(var(--qm-text-13) * 1.1));
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .row.member[aria-current="true"] {
    color: var(--qm-text);
  }

  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    font-variant-numeric: tabular-nums;
  }

  .dot {
    flex: none;
    width: calc(var(--qm-text-13) * 0.7);
    height: calc(var(--qm-text-13) * 0.7);
    border-radius: 50%;
  }

  .row.entry {
    padding-left: calc(var(--qm-space-2) + calc(var(--qm-text-13) * 1.1));
    font-size: var(--qm-text-12);
  }

  .row.slot .label {
    font-style: italic;
  }

  .set {
    padding: 2px var(--qm-space-2) 0 calc(var(--qm-space-2) + calc(var(--qm-text-13) * 1.1));
    color: var(--qm-text-muted);
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }

  .heading {
    padding: var(--qm-space-2) var(--qm-space-2) var(--qm-space-1);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    font-weight: 600;
  }
</style>
