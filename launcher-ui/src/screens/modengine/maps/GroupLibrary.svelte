<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Button, Callout } from "../../../components/ui";
  import { call, errorText } from "../../../lib/api";
  import { commands, type MapLibraryGroup } from "../../../lib/bindings";
  import { NAME_RE, freeName, getAt, setAt, type Obj } from "../../../lib/engine/mapedit";
  import { mapEdits } from "../../../lib/stores/mapedits.svelte";

  interface Props {
    folder: string;
    /** A group was taken in: the mod's pieces may have changed. */
    ontaken: () => void;
  }

  let { folder, ontaken }: Props = $props();

  let library = $state.raw<MapLibraryGroup[]>([]);
  let name = $state("");
  let error = $state<string | null>(null);
  let note = $state<string | null>(null);

  const groupPath = $derived(mapEdits.groupPath);
  const group = $derived(groupPath ? (getAt(mapEdits.doc, groupPath) as Obj | undefined) : undefined);
  // The picked group's own name to start with.
  $effect(() => {
    name = groupPath ? String(groupPath[groupPath.length - 1]) : "";
  });

  async function load() {
    library = await call(commands.engineMapLibrary()).catch(() => []);
  }
  $effect(() => {
    void load();
  });

  async function keep() {
    if (!group || !NAME_RE.test(name)) return;
    error = null;
    try {
      note = await call(commands.engineMapLibrarySave(folder, name, JSON.stringify(group)), { expect: ["invalid_input"] });
      await load();
    } catch (e) {
      error = errorText(e);
    }
  }

  async function take(entry: string) {
    error = null;
    note = null;
    try {
      const json = await call(commands.engineMapLibraryTake(folder, entry), { expect: ["not_found", "invalid_input"] });
      const free = freeName(entry, Object.keys((getAt(mapEdits.doc, ["groups"]) as Obj | undefined) ?? {}));
      mapEdits.change(setAt(mapEdits.doc, ["groups", free], JSON.parse(json) as Obj));
      mapEdits.sel = ["groups", free];
      ontaken();
    } catch (e) {
      error = errorText(e);
    }
  }
</script>

<div class="library">
  <p class="hint">{t("modengine.maps_editor.library_about")}</p>
  {#if group}
    <div class="keep">
      <input aria-label={t("modengine.maps_editor.library_name")} placeholder={t("modengine.maps_editor.library_name")} aria-invalid={name !== "" && !NAME_RE.test(name)} bind:value={name} />
      <Button size="sm" title={t("modengine.maps_editor.library_save_title")} onclick={keep} disabled={!NAME_RE.test(name)}>{t("modengine.maps_editor.library_save")}</Button>
    </div>
  {:else}
    <p class="hint">{t("modengine.maps_editor.library_pick")}</p>
  {/if}
  {#if error}<Callout tone="danger">{error}</Callout>{/if}
  {#if note}<p class="hint" role="status">{note}</p>{/if}
  <ul aria-label={t("modengine.maps_editor.library")}>
    {#each library as l (l.name)}
      <li>
        <span>{l.name}</span>
        <Button size="sm" variant="ghost" title={t("modengine.maps_editor.library_add_title")} onclick={() => void take(l.name)}>{t("modengine.maps_editor.library_add")}</Button>
      </li>
    {:else}
      <li class="hint">{t("modengine.maps_editor.library_empty")}</li>
    {/each}
  </ul>
</div>

<style>
  .library {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
  }

  .hint {
    margin: 0;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .keep {
    display: flex;
    gap: var(--qm-space-2);
  }

  .keep input {
    flex: 1;
    min-width: 0;
    font-family: var(--qm-font-mono);
  }

  ul {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: calc(var(--qm-text-13) * 2.2);
    padding: 0 var(--qm-space-1);
    border-bottom: 1px solid var(--qm-border);
    font-size: var(--qm-text-13);
  }
</style>
