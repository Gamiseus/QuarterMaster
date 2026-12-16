<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Button, Callout } from "../../../components/ui";
  import { lineRules } from "../../../lib/stores/linerules.svelte";

  interface Props {
    canMutate: boolean;
  }

  let { canMutate }: Props = $props();

  let reviewing = $state(false);
  let busy = $state(false);
  const uid = $props.id();

  const change = $derived(lineRules.change);
  const lines = $derived(change ? [...change.stacks, ...change.rungs] : []);

  async function run(on: boolean) {
    busy = true;
    try {
      await lineRules.set(on);
    } catch {
      // call() showed the error.
    } finally {
      busy = false;
    }
  }
</script>

<Callout tone="info" title={t("mods.line_rules_notice.newer_rules_for_shared_lines")} class="line-rules-notice">
  <p>
    {t("mods.line_rules_notice.text", { places: lineRules.countText })}
  </p>
  <div class="actions">
    <Button size="sm" variant="primary" disabled={!canMutate || busy} onclick={() => run(true)}>{t("mods.line_rules_notice.use_the_new_order")}</Button>
    <Button
      size="sm"
      disabled={lines.length === 0}
      aria-expanded={reviewing}
      aria-controls={`${uid}-review`}
      onclick={() => (reviewing = !reviewing)}
    >
      {t("common.review")}
    </Button>
    <Button size="sm" variant="ghost" disabled={!canMutate || busy} onclick={() => run(false)}>{t("mods.line_rules_notice.keep_the_older_order")}</Button>
  </div>
  {#if reviewing && lines.length > 0}
    <ul id={`${uid}-review`} class="review" aria-label={t("mods.line_rules_notice.what_changes")}>
      {#each lines as line, i (`${line}:${i}`)}<li>{line}</li>{/each}
    </ul>
  {/if}
</Callout>

<style>
  p {
    margin: 0;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-2);
    margin-top: var(--qm-space-2);
  }

  .review {
    max-height: 280px;
    margin: var(--qm-space-2) 0 0;
    padding: 0 0 0 var(--qm-space-4);
    overflow: auto;
    overflow-wrap: anywhere;
    color: var(--qm-text-muted);
  }
</style>
