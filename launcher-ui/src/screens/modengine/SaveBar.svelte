<script lang="ts">
  // The foot of a tool's panel: whether its work is saved, and what saves it or takes it back.
  import type { Snippet } from "svelte";
  import { t } from "../../lib/i18n.svelte";
  import { Button } from "../../components/ui";
  import { engine } from "../../lib/stores/engine.svelte";

  interface Props {
    dirty: boolean;
    saving: boolean;
    /** Why it can't be saved at all. */
    blocked?: string;
    onrevert: () => void;
    /** Takes the thing out of the mod, once it is in it and nothing waits to be saved. */
    onremove?: () => void;
    removeTitle?: string;
    /** What the last save did, or where this one goes. */
    children?: Snippet;
  }

  let { dirty, saving, blocked, onrevert, onremove, removeTitle, children }: Props = $props();
</script>

<footer class="savebar" aria-label={t("common.save")}>
  <div class="row">
    <Button size="sm" variant="primary" title="Ctrl+S" disabled={!dirty || saving || blocked !== undefined} aria-busy={saving} onclick={() => void engine.saveAll().catch(() => {})}>{saving ? t("common.saving") : t("common.save")}</Button>
    {#if dirty}
      <Button size="sm" variant="ghost" onclick={onrevert}>{t("modengine.sprite_view.revert")}</Button>
      <span class="state">{t("modengine.sprite_view.not_saved")}</span>
    {:else if onremove}
      <span class="remove"><Button size="sm" variant="ghost" title={removeTitle} onclick={onremove}>{t("modengine.patch_form.remove_from_mod")}</Button></span>
    {/if}
  </div>
  {#if blocked}<p>{blocked}</p>{:else}{@render children?.()}{/if}
</footer>

<style>
  .savebar {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: var(--qm-space-1);
    max-height: 40%;
    overflow: auto;
    padding: var(--qm-space-2) var(--qm-space-3);
    border-top: 1px solid var(--qm-border);
    background: var(--qm-band);
    font-size: var(--qm-text-12);
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .state {
    margin-left: auto;
    color: var(--qm-warn);
  }

  .remove {
    margin-left: auto;
  }

  .savebar :global(p) {
    margin: 0;
    color: var(--qm-text-muted);
    overflow-wrap: anywhere;
  }
</style>
