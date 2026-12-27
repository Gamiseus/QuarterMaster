<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import FileSource, { type ViewSource } from "./FileSource.svelte";
  import { Button, Dialog } from "./ui";

  interface Props {
    open?: boolean;
    title: string;
    files: ViewSource[];
  }

  let { open = $bindable(false), title, files }: Props = $props();

  let at = $state(0);
  const current = $derived(files[Math.min(at, files.length - 1)] ?? null);

  // A newly opened dialog starts on its first file.
  $effect(() => {
    void files;
    if (open) at = 0;
  });
</script>

<Dialog bind:open {title} size="lg" initialFocus="content">
  <div class="file-view" data-testid="file-view">
    {#if files.length > 1}
      <div class="qm-segments tabs" role="group" aria-label={t("common.version")}>
        {#each files as f, i (`${f.source}|${f.path}`)}
          <Button size="sm" variant="ghost" aria-pressed={i === at} onclick={() => (at = i)}>{f.label}</Button>
        {/each}
      </div>
    {/if}
    {#if open && current}<FileSource file={current} />{/if}
  </div>
  {#snippet footer()}
    <Button onclick={() => (open = false)}>{t("common.close")}</Button>
  {/snippet}
</Dialog>

<style>
  .file-view {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    min-width: 0;
  }

  .tabs {
    align-self: flex-start;
  }
</style>
