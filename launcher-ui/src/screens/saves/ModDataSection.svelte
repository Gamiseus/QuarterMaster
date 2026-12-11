<script lang="ts">
  import { Button, ConfirmDialog, Section } from "../../components/ui";
  import type { ModSaveData, SaveProfile } from "../../lib/bindings";
  import { saves } from "../../lib/stores/saves.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";

  interface Props {
    data: ModSaveData[];
    profile: SaveProfile;
    /** Why the save cannot be changed now; null when it can. */
    blocked: string | null;
  }

  let { data, profile, blocked }: Props = $props();

  /** The mod whose data the confirm dialog is about. */
  let removing = $state<ModSaveData | null>(null);
  let confirmOpen = $state(false);

  const lastUsed = $derived(new Set(Object.keys(profile.active_mods_fingerprint ?? {})));

  function keysText(d: ModSaveData): string {
    return `${d.keys.length} ${d.keys.length === 1 ? "key" : "keys"}: ${d.keys.join(", ")}`;
  }

  function ask(d: ModSaveData) {
    removing = d;
    confirmOpen = true;
  }

  async function remove() {
    const d = removing;
    if (!d) return;
    await saves.removeModData(profile.id, d.mod_id);
    toasts.info(`Removed the data of ${d.mod_id} from ${profile.name}. A backup was made first.`);
  }
</script>

<Section title="Mod data">
  <ul class="rows" data-testid="save-mod-data">
    {#each data as d (d.mod_id)}
      <li>
        <div class="what">
          <span class="id">{d.mod_id}</span>
          <span class="qm-muted">{keysText(d)}{lastUsed.has(d.mod_id) ? "" : " (not among the mods last used)"}</span>
        </div>
        <Button size="sm" disabled={blocked !== null} title={blocked ?? undefined} onclick={() => ask(d)}>
          Remove...
        </Button>
      </li>
    {/each}
  </ul>
  <p class="qm-muted note">Mods keep these values in the save with QM.Save. Removing a mod's data resets what it remembered for this slot.</p>
  {#if blocked}<p class="qm-muted note" role="note">{blocked}</p>{/if}
</Section>

<ConfirmDialog
  bind:open={confirmOpen}
  title="Remove the data of {removing?.mod_id ?? ''}?"
  body="The mod's values are taken out of {profile.name}'s save; the rest of the save stays as it is. A backup is made first."
  confirmLabel="Remove"
  confirmDisabled={blocked !== null}
  onconfirm={remove}
/>

<style>
  .rows {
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
    gap: var(--qm-space-3);
    padding: var(--qm-space-2) 0;
    border-bottom: 1px solid var(--qm-border);
  }

  .what {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    font-size: var(--qm-text-13);
  }

  .id {
    font-family: var(--qm-font-mono);
  }

  .note {
    margin: var(--qm-space-2) 0 0;
    font-size: var(--qm-text-12);
  }
</style>
