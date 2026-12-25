<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { KeyValueList, Section } from "../../components/ui";
  import type { SaveSummary } from "../../lib/bindings";
  import { modeSections, squadRows } from "../../lib/saves/dossier";

  interface Props {
    summary: SaveSummary;
  }

  let { summary }: Props = $props();

  const sections = $derived(modeSections(summary));
  const squad = $derived(squadRows(summary));
</script>

<!-- One section per game mode the save has progress in; the save keeps them apart. -->
{#each sections as sec (sec.mode)}
  <Section title={sec.title}>
    <KeyValueList label={t("saves.dossier_tab.figures", { title: sec.title })} items={sec.rows} />
  </Section>
{/each}
<Section title={t("saves.dossier_tab.squad")}>
  <KeyValueList label={t("saves.dossier_tab.squad_figures")} items={squad} />
</Section>
