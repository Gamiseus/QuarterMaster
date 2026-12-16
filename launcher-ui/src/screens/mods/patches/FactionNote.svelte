<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Callout } from "../../../components/ui";
  import type { PreviewImpact } from "../../../lib/bindings";
  import { factionChanges } from "../../../lib/patches/impact";

  interface Props {
    impact: PreviewImpact | null;
    modNames: Record<string, string>;
  }

  let { impact, modNames }: Props = $props();

  /** Sides whose faction the change switches (D73). */
  const changes = $derived(factionChanges(impact, (id) => modNames[id] ?? modNames[id.toLowerCase()] ?? id));
</script>

{#if changes.length > 0}
  <Callout tone="warn" title={t("mods.faction_note.this_changes_which_faction_a")}>
    <ul class="factions">
      {#each changes as c (c)}<li>{c}.</li>{/each}
    </ul>
    <p>{t("mods.faction_note.switching_factions_resets_that_side")}</p>
  </Callout>
{/if}

<style>
  .factions {
    margin: 0;
    padding-left: var(--qm-space-4);
  }

  p {
    margin: var(--qm-space-1) 0 0;
  }
</style>
