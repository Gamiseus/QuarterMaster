<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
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
    return t("saves.mod_data_section.keys", { count: d.keys.length, keys: d.keys.join(", ") });
  }

  function ask(d: ModSaveData) {
    removing = d;
    confirmOpen = true;
  }

  async function remove() {
    const d = removing;
    if (!d) return;
    await saves.removeModData(profile.id, d.mod_id);
    toasts.info(t("saves.mod_data_section.removed", { mod: d.mod_id, slot: profile.name }));
  }
</script>

<Section title={t("saves.mod_data_section.mod_data")}>
  <ul class="rows" data-testid="save-mod-data">
    {#each data as d (d.mod_id)}
      <li>
        <div class="what">
          <span class="id">{d.mod_id}</span>
          <span class="qm-muted">{keysText(d)}{lastUsed.has(d.mod_id) ? "" : " " + t("saves.mod_data_section.not_last_used")}</span>
        </div>
        <Button size="sm" disabled={blocked !== null} title={blocked ?? undefined} onclick={() => ask(d)}>
          {t("common.remove_more")}
        </Button>
      </li>
    {/each}
  </ul>
  <p class="qm-muted note">{t("saves.mod_data_section.mods_keep_these_values_in")}</p>
  {#if blocked}<p class="qm-muted note" role="note">{blocked}</p>{/if}
</Section>

<ConfirmDialog
  bind:open={confirmOpen}
  title={t("saves.mod_data_section.confirm_title", { mod: removing?.mod_id ?? "" })}
  body={t("saves.mod_data_section.confirm_body", { slot: profile.name })}
  confirmLabel={t("common.remove")}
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
    padding: 5px 0;
  }

  li + li {
    border-top: 1px solid var(--qm-border);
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
    overflow-wrap: anywhere;
  }

  .note {
    margin: 0;
    font-size: var(--qm-text-12);
  }
</style>
