<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { call } from "../../../lib/api";
  import { commands, type MapPieceChoice, type SpriteItem } from "../../../lib/bindings";
  import { setsOf } from "../../../lib/engine/mapedit";
  import { mapEdits } from "../../../lib/stores/mapedits.svelte";
  import { pullable } from "./pull.svelte";

  interface Props {
    folder: string;
    /** Bumped when the mod's pieces may have changed (a group taken from the library). */
    rev: number;
  }

  let { folder, rev }: Props = $props();

  const SHOWN = 160;
  let catalogue = $state.raw<MapPieceChoice[]>([]);
  let search = $state("");
  let kind = $state("all");
  /** Each picture's data URL once read, by its sprite. */
  let thumbs = $state(new Map<string, string>());
  const asked = new Set<string>();

  $effect(() => {
    void rev;
    call(commands.engineMapCatalogue(folder))
      .then((c) => (catalogue = c))
      .catch(() => {});
  });

  const kinds = $derived(["all", ...new Set(catalogue.map((c) => c.kind))]);
  const matching = $derived(catalogue.filter((c) => (kind === "all" || c.kind === kind) && (!search || `${c.kind} ${c.name}`.toLowerCase().includes(search.toLowerCase()))));
  const shown = $derived(matching.slice(0, SHOWN));
  /** What a click adds a piece to: the group picked, or a buildings or objects entry. */
  const target = $derived(
    mapEdits.groupPath
      ? String(mapEdits.groupPath[mapEdits.groupPath.length - 1])
      : mapEdits.kind === "entry" && mapEdits.sel[0] !== "roads"
        ? t("modengine.maps_editor.entry_n", { list: String(mapEdits.sel[0]), n: Number(mapEdits.sel[1]) + 1 })
        : null,
  );
  const sets = $derived(setsOf(mapEdits.doc));

  const thumbKey = (p: SpriteItem) => `${p.sprite.source}:${p.sprite.owner}:${p.sprite.path}`;
  $effect(() => {
    for (const c of shown) {
      const p = c.picture;
      if (!p) continue;
      const k = thumbKey(p);
      if (asked.has(k)) continue;
      asked.add(k);
      call(commands.engineSpriteImage(p.sprite), { expect: ["not_found", "invalid_input"] })
        .then((url) => (thumbs = new Map(thumbs).set(k, url)))
        .catch(() => {});
    }
  });

  const nameOf = (c: MapPieceChoice) => (c.kind === "object" || c.kind === "image" ? c.name : `${c.kind} ${c.name}`);
</script>

<div class="picker">
  <input type="search" placeholder={t("modengine.maps_editor.search")} aria-label={t("modengine.maps_editor.search")} bind:value={search} />
  <div class="kinds" role="group" aria-label={t("modengine.maps_editor.kinds")}>
    {#each kinds as k (k)}
      <button type="button" aria-pressed={kind === k} onclick={() => (kind = k)}>{k === "all" ? t("modengine.maps_editor.kind_all") : k}</button>
    {/each}
  </div>
  <p class="hint">
    {target ? t("modengine.maps_editor.adds_to", { name: target }) : t("modengine.maps_editor.pick_a_group")}
    {t("modengine.maps_editor.drag_to_map")}
  </p>
  <label class="set">
    <span>{t("modengine.maps_editor.place_set")}</span>
    <input type="text" list="maps-place-sets" placeholder={t("modengine.maps_editor.place_set_none")} bind:value={mapEdits.placeSet} />
    <datalist id="maps-place-sets">{#each sets as s (s)}<option value={s}></option>{/each}</datalist>
  </label>
  <ul class="grid" aria-label={t("modengine.maps_editor.pieces")}>
    {#each shown as c (`${c.kind}:${c.name}`)}
      {@const url = c.picture ? thumbs.get(thumbKey(c.picture)) : undefined}
      <li>
        <button
          type="button"
          class="tile"
          use:pullable={() => ({ what: { piece: `${c.kind}:${c.name}` }, label: nameOf(c), picture: url })}
          title={`${nameOf(c)} - ${t("modengine.maps_editor.add_to_group")}`}
          aria-disabled={!target}
          onclick={() => target && mapEdits.addMember(c.kind, c.name)}
        >
          {#if url}<img src={url} alt="" draggable="false" />{:else}<span class="blank" aria-hidden="true">{c.kind}</span>{/if}
          <span class="name">{nameOf(c)}</span>
        </button>
      </li>
    {/each}
  </ul>
  {#if matching.length > SHOWN}<p class="hint">{t("modengine.maps_editor.more_pieces", { count: matching.length - SHOWN })}</p>{/if}
</div>

<style>
  .picker {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
  }

  .set {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    font-size: var(--qm-text-12);
  }

  .set span {
    color: var(--qm-text-muted);
    white-space: nowrap;
  }

  .set input {
    flex: 1;
    min-width: 0;
  }

  .kinds {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-1);
  }

  .kinds button {
    padding: 1px var(--qm-space-2);
    border: 1px solid var(--qm-border);
    border-radius: 999px;
    background: none;
    color: var(--qm-text-muted);
    font: inherit;
    font-size: var(--qm-text-12);
    cursor: pointer;
  }

  .kinds button[aria-pressed="true"] {
    border-color: var(--qm-accent);
    color: var(--qm-text);
  }

  .hint {
    margin: 0;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(calc(var(--qm-text-13) * 6.8), 1fr));
    gap: var(--qm-space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    width: 100%;
    padding: var(--qm-space-1);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-canvas);
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  .tile:hover:not([aria-disabled="true"]) {
    border-color: var(--qm-accent);
  }

  /* Still dragged onto a group in the outline. */
  .tile[aria-disabled="true"] {
    cursor: grab;
    opacity: 0.6;
  }

  .tile img,
  .blank {
    width: calc(var(--qm-text-13) * 3.7);
    height: calc(var(--qm-text-13) * 3.7);
    object-fit: contain;
  }

  .blank {
    display: grid;
    place-items: center;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .name {
    width: 100%;
    overflow: hidden;
    font-size: var(--qm-text-12);
    text-align: center;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
