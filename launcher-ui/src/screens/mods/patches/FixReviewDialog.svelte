<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { Button, Dialog, RadioGroup } from "../../../components/ui";
  import type { FixView } from "../../../lib/bindings";
  import { patchText, reviewActions, snapshotParts } from "../../../lib/patches/fixlist";
  import { fixes } from "../../../lib/stores/fixes.svelte";

  interface Props {
    open?: boolean;
    fix: FixView | null;
    canMutate: boolean;
    /** The user chose to undo the fix: the caller previews it first. */
    onundo: (fix: FixView) => void;
    /** The user chose to pick a new line for an Anchor fix that uses its own line (§11.4). */
    onrepick?: (fix: FixView) => void;
  }

  let { open = $bindable(false), fix, canMutate, onundo, onrepick }: Props = $props();

  let busy = $state(false);
  /** The patch picked among the fix's candidates (§9.3). */
  let pick = $state<string | undefined>(undefined);
  $effect.pre(() => {
    void fix?.id;
    pick = undefined;
  });

  const actions = $derived(fix ? reviewActions(fix) : { keep: t("mods.fixes.keep_fix"), undo: t("mods.fixes.remove_fix"), then: "accept" as const });
  const candidates = $derived(
    (fix?.candidates ?? []).map((c) => ({ value: c.patch_id, label: patchText(c), description: c.name && c.name !== c.patch_id ? c.patch_id : undefined })),
  );
  /** Game files the fix's patches target that changed since it was made or accepted (D74). */
  const gameDrift = $derived(fix?.game_drift ?? []);
  /** Patch labels by id, for the diff headings. */
  const labelOf = (id: string) => {
    for (const l of [fix?.patch, ...(fix?.related ?? [])]) if (l && l.patch_id === id) return patchText(l);
    return id;
  };

  async function keep() {
    if (!fix) return;
    if (actions.then === "repick") {
      const f = fix;
      open = false;
      onrepick?.(f);
      return;
    }
    if (actions.then === "rebind" && !pick) return;
    busy = true;
    try {
      if (actions.then === "rebind" && pick) await fixes.rebind(fix.id, pick);
      else await fixes.accept(fix.id);
      open = false;
    } catch {
      // call() already reported it.
    } finally {
      busy = false;
    }
  }

  function undo() {
    if (!fix) return;
    const f = fix;
    open = false;
    onundo(f);
  }
</script>

<Dialog bind:open title={fix ? t("mods.fix_review_dialog.title", { name: fix.label }) : t("mods.fix_review_dialog.title_plain")} description={qm(fix?.status_text)} size="lg" initialFocus="content" dismissible={!busy}>
  {#if fix}
    <div class="review">
      {#if gameDrift.length > 0}
        <section class="drift" aria-label={t("mods.fix_review_dialog.game_files_that_changed")}>
          <h4>{t("mods.fix_review_dialog.the_game_changed_since_you")}</h4>
          <ul class="files">
            {#each gameDrift as g (g.file)}
              <li><code>{g.file}</code> {g.after ? t("mods.fix_review_dialog.changed") : t("mods.fix_review_dialog.gone")}</li>
            {/each}
          </ul>
          <p class="qm-muted">{t("mods.fix_review_dialog.check_that_the_fix_still")}</p>
        </section>
      {/if}
      {#each fix.drift ?? [] as d (d.patch_id)}
        <section class="drift" aria-label={t("mods.fix_review_dialog.changes_to", { name: labelOf(d.patch_id) })}>
          <h4>{labelOf(d.patch_id)}{d.role === "anchor_target" ? " " + t("mods.fix_review_dialog.anchor_target") : ""}</h4>
          <p class="qm-muted">
            {t("mods.fix_review_dialog.then_now", { then: d.before.mod_version ? " " + t("mods.fix_review_dialog.version", { version: d.before.mod_version }) : "", now: d.after.mod_version ? " " + t("mods.fix_review_dialog.version", { version: d.after.mod_version }) : "" })}
          </p>
          {#each snapshotParts(d.before, d.after) as part (part.label)}
            <p class="part">{part.label}</p>
            <ol class="diff" aria-label={part.label}>
              {#each part.rows as row, i (i)}
                <li class={row.kind}>
                  <span class="sign" aria-hidden="true">{row.kind === "added" ? "+" : row.kind === "removed" ? "-" : ""}</span>
                  <span class="qm-visually-hidden">{row.kind === "added" ? `${t("mods.fix_option.now")}: ` : row.kind === "removed" ? `${t("mods.fix_option.was")}: ` : ""}</span>
                  <code>{row.text}</code>
                </li>
              {/each}
            </ol>
          {/each}
          {#if d.before.truncated || d.after.truncated}
            <p class="qm-muted">{t("mods.fix_review_dialog.the_text_is_long_so")}</p>
          {/if}
        </section>
      {:else}
        {#if gameDrift.length === 0}<p>{qm(fix.status_text)}</p>{/if}
      {/each}
      {#if candidates.length > 0}
        <RadioGroup label={t("mods.fix_review_dialog.which_patch_is_this_fix")} items={candidates} bind:value={pick} />
      {/if}
    </div>
  {/if}
  {#snippet footer()}
    <Button disabled={busy} onclick={() => (open = false)}>{t("common.cancel")}</Button>
    <Button disabled={busy || !canMutate} onclick={undo}>{actions.undo}...</Button>
    <Button
      variant="primary"
      disabled={busy || !canMutate || (actions.then === "rebind" && !pick) || (actions.then === "repick" && !onrepick)}
      aria-busy={busy}
      onclick={keep}>{actions.keep}</Button
    >
  {/snippet}
</Dialog>

<style>
  .review {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-4);
  }

  .drift {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
  }

  h4,
  p {
    margin: 0;
  }

  h4 {
    font-size: var(--qm-text-14);
  }

  .files {
    margin: 0;
    padding-left: var(--qm-space-4);
  }

  .files code {
    font-family: var(--qm-font-mono);
  }

  .part {
    font-weight: 600;
    font-size: var(--qm-text-13);
  }

  .diff {
    margin: 0;
    padding: var(--qm-space-2) 0;
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-raised);
    list-style: none;
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }

  .diff li {
    display: flex;
    gap: var(--qm-space-2);
    padding: 0 var(--qm-space-3);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .diff li.added {
    background: color-mix(in srgb, var(--qm-ok) 14%, transparent);
  }

  .diff li.removed {
    background: color-mix(in srgb, var(--qm-danger) 14%, transparent);
  }

  .sign {
    flex: none;
    width: 1ch;
    color: var(--qm-text-muted);
  }

  code {
    font: inherit;
  }
</style>
