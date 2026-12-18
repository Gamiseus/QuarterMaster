<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { EmptyState, KeyValueList, Section } from "../../components/ui";
  import type { SaveProfile, SaveSummary } from "../../lib/bindings";
  import { isEmptySave, modeSections, squadRows } from "../../lib/saves/dossier";
  import ModDataSection from "./ModDataSection.svelte";

  interface Props {
    summary: SaveSummary;
    profile: SaveProfile;
    /** Why the save cannot be changed now; null when it can. */
    blocked?: string | null;
  }

  let { summary, profile, blocked = null }: Props = $props();

  const sections = $derived(modeSections(summary));
  const squad = $derived(squadRows(summary));
  const mods = $derived(
    Object.entries(profile.active_mods_fingerprint ?? {})
      .filter((e): e is [string, string] => e[1] !== undefined)
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([id, version]) => ({ label: id, value: version, mono: true })),
  );
</script>

<div class="dossier">
  {#if isEmptySave(summary)}
    <EmptyState title={t("saves.dossier_tab.no_progress_yet")} body={t("saves.dossier_tab.empty_text")} />
  {:else}
    <!-- One section per game mode the save has progress in; the save keeps them apart. -->
    {#each sections as sec (sec.mode)}
      <Section title={sec.title}>
        <KeyValueList label={t("saves.dossier_tab.figures", { title: sec.title })} items={sec.rows} />
      </Section>
    {/each}
    <Section title={t("saves.dossier_tab.squad")}>
      <KeyValueList label={t("saves.dossier_tab.squad_figures")} items={squad} />
    </Section>
  {/if}

  <Section title={t("saves.dossier_tab.mods_last_used")}>
    {#if mods.length > 0}
      <KeyValueList label={t("saves.dossier_tab.mods_last_used_with_this")} items={mods} />
    {:else}
      <p class="qm-muted none">{t("saves.dossier_tab.no_mods_recorded_for_this")}</p>
    {/if}
  </Section>

  {#if summary.mod_data && summary.mod_data.length > 0}
    <ModDataSection data={summary.mod_data} {profile} {blocked} />
  {/if}
</div>

<style>
  .dossier {
    display: flex;
    flex-direction: column;
    gap: var(--qm-gap-section);
    container-type: inline-size;
  }

  /* Wide enough for two columns of figures: use them rather than one long list. */
  @container (min-width: 760px) {
    .dossier :global(.qm-kv) {
      display: grid;
      grid-template-columns: repeat(2, minmax(0, 1fr));
      column-gap: var(--qm-space-6);
    }
  }

  @container (760px <= width < 1500px) {
    .dossier :global(.qm-kv .row:nth-last-child(2):nth-child(odd)) {
      border-bottom: 0;
    }
  }

  /* A maximised window: three columns, so the figures do not sit far from their labels' neighbours. */
  @container (min-width: 1500px) {
    .dossier :global(.qm-kv) {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }

    /* The last line of the grid has no rule under it. */
    .dossier :global(.qm-kv .row:nth-child(3n + 1):nth-last-child(-n + 3)),
    .dossier :global(.qm-kv .row:nth-child(3n + 1):nth-last-child(-n + 3) ~ .row) {
      border-bottom: 0;
    }
  }

  .none {
    margin: 0;
    font-size: var(--qm-text-13);
  }
</style>
