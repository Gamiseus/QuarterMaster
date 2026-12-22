<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { fieldMatches, sectionsOf, setCount, type Field, type Path } from "../../../lib/engine/mapedit";
  import { mapEdits } from "../../../lib/stores/mapedits.svelte";
  import SchemaField from "./SchemaField.svelte";

  interface Props {
    fields: Field[];
    layout: [string, string[]][];
    /** The object the fields are keys of. */
    path: Path;
    /** What the panel's search asks for: only the fields that match, every heading open. */
    query: string;
  }

  let { fields, layout, path, query }: Props = $props();

  const sections = $derived(sectionsOf(fields, layout));
  /** Headings opened or closed by hand, by id; else the first heading and those with a key set. */
  let toggled = $state<Record<string, boolean>>({});
  // Another object: each heading as it starts again.
  const pathKey = $derived(path.join("/"));
  $effect(() => {
    void pathKey;
    toggled = {};
  });

  /** Each heading's text, by its id in the layout. */
  const TITLES: Record<string, string> = {
    map: "modengine.maps_editor.section_map",
    game_pieces: "modengine.maps_editor.section_game_pieces",
    images: "modengine.maps_editor.section_images",
    placing: "modengine.maps_editor.section_placing",
    where: "modengine.maps_editor.section_where",
    weights: "modengine.maps_editor.section_weights",
    parent: "modengine.maps_editor.section_parent",
    paths: "modengine.maps_editor.section_paths",
    battle: "modengine.maps_editor.section_battle",
    area: "modengine.maps_editor.section_area",
    placed: "modengine.maps_editor.section_placed",
    piece: "modengine.maps_editor.section_piece",
    look: "modengine.maps_editor.section_look",
    more: "modengine.maps_editor.section_more",
    hand: "modengine.maps_editor.section_hand",
    entry: "modengine.maps_editor.section_entry",
  };
  const title = (id: string) => t(TITLES[id] ?? TITLES.more);
</script>

{#each sections as s, i (s.id)}
  {@const shown = s.fields.filter((f) => fieldMatches(f, query))}
  {@const n = setCount(mapEdits.doc, path, s.fields)}
  {#if shown.length > 0}
    <details
      class="section"
      open={query.trim() !== "" || (toggled[s.id] ?? (i === 0 || n > 0))}
      ontoggle={(e) => {
        if (query.trim() === "") toggled[s.id] = e.currentTarget.open;
      }}
    >
      <summary>
        <span>{title(s.id)}</span>
        {#if n > 0}<span class="count">{t("modengine.maps_editor.set_count", { count: n })}</span>{/if}
      </summary>
      <div class="body">
        {#each shown as f (f.key)}<SchemaField field={f} {path} keep={path.length} />{/each}
      </div>
    </details>
  {/if}
{/each}

<style>
  .section {
    border-top: 1px solid var(--qm-border);
  }

  summary {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    padding: var(--qm-space-2) 0;
    color: var(--qm-text);
    font-size: var(--qm-text-12);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    cursor: pointer;
    user-select: none;
  }

  .count {
    color: var(--qm-accent-text);
    font-weight: 400;
    letter-spacing: 0;
    text-transform: none;
  }

  .body {
    padding-bottom: var(--qm-space-2);
  }
</style>
