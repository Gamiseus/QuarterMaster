<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { Button, Callout } from "../../components/ui";
  import { updates } from "../../lib/stores/updates.svelte";
</script>

<!-- One note for the whole check, never one per mod: github.com answered 429 to a fallback check. -->
{#if updates.busy}
  <Callout tone="warn" title={t("mods.updates_note.github_is_busy_some_mods")}>
    <p>{t("mods.updates_note.try_again_later")}</p>
    {#snippet action()}
      <Button size="sm" onclick={() => updates.refresh().catch(() => {})}>{t("common.refresh")}</Button>
    {/snippet}
  </Callout>
{/if}
