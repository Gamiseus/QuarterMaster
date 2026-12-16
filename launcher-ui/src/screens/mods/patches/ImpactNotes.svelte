<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Callout } from "../../../components/ui";
  import type { PreviewImpact } from "../../../lib/bindings";
  import { outcomeChanges } from "../../../lib/patches/impact";
  import FactionNote from "./FactionNote.svelte";
  import StackChangeList from "./StackChangeList.svelte";

  interface Props {
    impact: PreviewImpact;
    modNames: Record<string, string>;
    name: (patchId: string) => string;
  }

  let { impact, modNames, name }: Props = $props();

  const outcomes = $derived(outcomeChanges(impact, name));
  const stacks = $derived(impact.stack_changes ?? []);
  const nothing = $derived(
    impact.files_changed.length === 0 &&
      outcomes.length === 0 &&
      stacks.length === 0 &&
      impact.compile_errors_fixed.length === 0 &&
      (impact.faction_changes ?? []).length === 0,
  );
</script>

<div class="impact">
  {#if impact.breaks_file}
    <Callout tone="danger" title={t("mods.impact_notes.this_change_would_stop_a")}>
      {t("mods.impact_notes.would_not_compile", { files: impact.compile_errors_new.join(", ") })}
    </Callout>
  {/if}
  <FactionNote {impact} {modNames} />
  {#if nothing}
    <p class="qm-muted">{t("mods.impact_notes.the_game_code_does_not")}</p>
  {/if}
  {#if outcomes.length > 0}
    <p>{t("mods.fix_option.also", { effects: outcomes.join("; ") })}</p>
  {/if}
  {#if impact.compile_errors_fixed.length > 0}
    <p>{t("mods.fix_option.compiles_again", { files: impact.compile_errors_fixed.join(", ") })}</p>
  {/if}
  {#if impact.files_changed.length > 0}
    <p class="qm-muted">{t("mods.impact_notes.changes_files", { count: impact.files_changed.length, files: impact.files_changed.join(", ") })}</p>
  {/if}
  {#if stacks.length > 0}
    <p>{t("mods.impact_notes.order_at", { count: stacks.length })}</p>
    <StackChangeList changes={stacks} {modNames} />
  {/if}
</div>

<style>
  .impact {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
  }

  p {
    margin: 0;
  }
</style>
