<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { KeyValueList, Section } from "../../components/ui";
  import type { SaveProfile } from "../../lib/bindings";
  import { mods as library } from "../../lib/stores/mods.svelte";

  interface Props {
    profile: SaveProfile;
  }

  let { profile }: Props = $props();

  // The save knows ids; an installed mod is shown by its name.
  const names = $derived(new Map(library.list.status === "ready" ? library.list.data.map((m) => [m.id, m.name]) : []));
  const mods = $derived(
    Object.entries(profile.active_mods_fingerprint ?? {})
      .filter((e): e is [string, string] => e[1] !== undefined)
      .map(([id, version]) => ({ label: names.get(id) ?? id, value: version, mono: true }))
      .sort((a, b) => a.label.localeCompare(b.label)),
  );
</script>

<Section title={t("saves.dossier_tab.mods_last_used")}>
  {#if mods.length > 0}
    <KeyValueList label={t("saves.dossier_tab.mods_last_used_with_this")} items={mods} />
  {:else}
    <p class="qm-muted">{t("saves.dossier_tab.no_mods_recorded_for_this")}</p>
  {/if}
</Section>

<style>
  p {
    margin: 0;
    font-size: var(--qm-text-13);
  }
</style>
