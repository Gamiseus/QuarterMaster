<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Button, Menu } from "../../../components/ui";
  import { IconChevronDown } from "../../../components/icons";
  import { ENTRY_LISTS, GROUP_DRAG, PIECE_DRAG, groupColour, groupTree, memberLabel, setsOf, sharesOf, slotKind, summaryOf, type Json, type Path } from "../../../lib/engine/mapedit";
  import { carriedBy } from "../../../lib/engine/maparea";
  import { mapEdits } from "../../../lib/stores/mapedits.svelte";

  const tree = $derived(groupTree(mapEdits.doc));
  const fixed = $derived(Array.isArray(mapEdits.doc.fixed) ? mapEdits.doc.fixed : []);
  const selKey = $derived(mapEdits.sel.join("/"));
  /** The group a dragged piece would join. */
  let over = $state<string | null>(null);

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

  /** One tab stop for the outline: the arrows, Home and End move along its rows and pick them. */
  function keys(e: KeyboardEvent) {
    const rows = [...(e.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>("button.row")];
    const i = rows.indexOf(document.activeElement as HTMLButtonElement);
    const next = e.key === "ArrowDown" ? i + 1 : e.key === "ArrowUp" ? i - 1 : e.key === "Home" ? 0 : e.key === "End" ? rows.length - 1 : null;
    if (next === null || i < 0) return;
    e.preventDefault();
    const to = rows[Math.max(0, Math.min(rows.length - 1, next))];
    to.click();
    to.focus();
  }

  function drop(e: DragEvent, path: Path) {
    e.preventDefault();
    over = null;
    const piece = e.dataTransfer?.getData(PIECE_DRAG) ?? "";
    const at = piece.indexOf(":");
    if (at > 0) mapEdits.addMember(piece.slice(0, at), piece.slice(at + 1), path);
  }
</script>

<div class="outline">
  <div class="tools">
    <Button size="sm" variant="ghost" title={t("modengine.maps_editor.add_group_title")} onclick={() => mapEdits.addGroup(false)}>{t("modengine.maps_editor.add_group")}</Button>
    <Button size="sm" variant="ghost" title={t("modengine.maps_editor.add_child_title")} onclick={() => mapEdits.addGroup(true)} disabled={!mapEdits.groupPath}>{t("modengine.maps_editor.add_child")}</Button>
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
    <Button size="sm" variant="ghost" title={t("modengine.maps_editor.remove_title")} onclick={() => mapEdits.removeSelected()} disabled={mapEdits.sel.length === 0}>{t("modengine.maps_editor.remove")}</Button>
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <ul class="tree" aria-label={t("modengine.maps_editor.tree")} aria-describedby="maps-outline-keys" onkeydown={keys}>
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
          draggable="true"
          title={t("modengine.maps_editor.group_drag_title")}
          ondragstart={(e) => e.dataTransfer?.setData(GROUP_DRAG, n.name)}
          tabindex={on(n.path) ? 0 : -1}
          aria-current={on(n.path) ? "true" : undefined}
          onclick={() => (mapEdits.sel = n.path)}
          ondragover={(e) => {
            e.preventDefault();
            over = key;
          }}
          ondragleave={() => (over = null)}
          ondrop={(e) => drop(e, n.path)}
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
  <p id="maps-outline-keys" class="qm-visually-hidden">{t("modengine.maps_editor.tree_keys")}</p>
</div>

<style>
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
