<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { Button, Callout, Checkbox, Dialog, EmptyState, Select, Skeleton } from "../../../components/ui";
  import { call, errorText } from "../../../lib/api";
  import { commands, type FixDraft, type PreviewResult, type SharedStack } from "../../../lib/bindings";
  import { blockLabel } from "../../../lib/patches/stacks";
  import { fixes } from "../../../lib/stores/fixes.svelte";
  import { loadOrder } from "../../../lib/stores/loadorder.svelte";
  import ImpactNotes from "./ImpactNotes.svelte";
  import StackCard from "./StackCard.svelte";

  interface Props {
    modNames: Record<string, string>;
    canMutate: boolean;
  }

  let { modNames, canMutate }: Props = $props();

  // Every shared line in the profile, grouped by file. A block moves with a StackRule fix (D55),
  // always through the preview.
  let stacks = $state<{ status: "loading" } | { status: "ready"; data: SharedStack[] } | { status: "error"; message: string }>({ status: "loading" });
  let seq = 0;

  type Preview = { status: "loading" } | { status: "ready"; data: PreviewResult } | { status: "error"; message: string };
  /** A move waiting for Apply. */
  let pending = $state<{ stack: SharedStack; patchId: string; draft: FixDraft; preview: Preview } | null>(null);
  let confirmOpen = $state(false);
  /** "I understand" for a move that puts a mod's block above one it depends on (D56). */
  let understood = $state(false);
  let busy = $state(false);
  let previewSeq = 0;

  const modName = (id: string) => modNames[id] ?? id;

  async function load() {
    const mine = ++seq;
    try {
      const data = await call(commands.stacksGet(null), { expect: ["conflict"] });
      if (mine === seq) stacks = { status: "ready", data };
    } catch (e) {
      if (mine === seq) stacks = { status: "error", message: errorText(e) };
    }
  }

  // Reload with every new simulation (a mode change, a mod change, a new fix).
  $effect(() => {
    if (loadOrder.simulation.status === "ready") void load();
  });

  let sort = $state<"file" | "mods">("file");
  const mods = (s: SharedStack) => new Set(s.blocks.map((b) => b.mod_id)).size;
  const byFile = $derived.by(() => {
    if (stacks.status !== "ready") return [];
    if (sort === "mods") return [...stacks.data].sort((a, b) => mods(b) - mods(a)).map((s): [string, SharedStack[]] => [s.target_file, [s]]);
    const out = new Map<string, SharedStack[]>();
    for (const s of stacks.data) out.set(s.target_file, [...(out.get(s.target_file) ?? []), s]);
    return [...out];
  });

  async function preview(draft: FixDraft, file: string) {
    const mine = ++previewSeq;
    if (pending) pending.preview = { status: "loading" };
    try {
      const data = await call(commands.simulationPreview({ add_fixes: [draft], focus_file: file }), { expect: ["cancelled", "conflict", "invalid_input"] });
      if (mine === previewSeq && pending) pending.preview = { status: "ready", data };
    } catch (e) {
      if (mine === previewSeq && pending) pending.preview = { status: "error", message: errorText(e) };
    }
  }

  function onmove(stack: SharedStack, patchId: string, draft: FixDraft) {
    if (!canMutate) return;
    pending = { stack, patchId, draft, preview: { status: "loading" } };
    understood = false;
    confirmOpen = true;
    void preview(draft, stack.target_file);
  }

  async function apply() {
    if (!pending || busy) return;
    busy = true;
    try {
      await fixes.create(pending.draft);
      confirmOpen = false;
    } catch {
      // call() showed the error.
    } finally {
      busy = false;
    }
  }

  /** A block's name in the pending stack: the mod, plus the patch when the mod has several there. */
  function blockName(s: SharedStack, id: string | null | undefined): string {
    const b = s.blocks.find((x) => x.patch_id === id);
    return b ? blockLabel(b, s.blocks, modName) : (id ?? "");
  }

  function moveText(p: NonNullable<typeof pending>): string {
    const c = p.draft.change;
    if (c.kind !== "stack_rule") return "";
    const args = { name: blockName(p.stack, p.patchId), line: p.stack.file_line, file: p.stack.target_file };
    const before = p.stack.side === "before";
    if (c.below_patch_id) {
      const other = blockName(p.stack, c.below_patch_id);
      return before ? t("mods.stack_view.move_below_before", { ...args, other }) : t("mods.stack_view.move_below_after", { ...args, other });
    }
    const other = blockName(p.stack, c.above_patch_id);
    return before ? t("mods.stack_view.move_above_before", { ...args, other }) : t("mods.stack_view.move_above_after", { ...args, other });
  }
</script>

<div class="stack-view">
  {#if stacks.status === "loading"}
    <div aria-busy="true" aria-label={t("mods.stack_view.loading_shared_lines")}><Skeleton lines={4} /></div>
  {:else if stacks.status === "error"}
    <Callout tone="danger" title={t("mods.stack_view.could_not_load_the_shared")}>
      {qm(stacks.message)}
      {#snippet action()}<Button size="sm" onclick={() => load()}>{t("common.retry")}</Button>{/snippet}
    </Callout>
  {:else if byFile.length === 0}
    <EmptyState title={t("mods.stack_view.no_shared_lines")} body={t("mods.stack_view.empty_text")} />
  {:else}
    {#if stacks.data.length > 1}
      <Select
        class="sort"
        label={t("mods.stack_view.sort")}
        hideLabel
        items={[
          { value: "file", label: t("mods.stack_view.sort_file") },
          { value: "mods", label: t("mods.stack_view.sort_mods") },
        ]}
        bind:value={sort}
      />
    {/if}
    {#each byFile as [file, list] (list[0].stack_key)}
      <section aria-label={t("mods.stack_view.shared_in", { file })}>
        <h4 class="qm-band file">{file}</h4>
        <div class="stacks">
          {#each list as s (s.stack_key)}
            <StackCard stack={s} {modName} {canMutate} {onmove} />
          {/each}
        </div>
      </section>
    {/each}
  {/if}
</div>

{#if pending}
  {@const p = pending}
  {@const breaks = p.preview.status === "ready" && p.preview.data.impact.breaks_file}
  {@const warnings = p.preview.status === "ready" ? (p.preview.data.impact.relation_warnings ?? []) : []}
  <Dialog
    bind:open={confirmOpen}
    title={t("mods.stack_view.move_title", { name: blockName(p.stack, p.patchId) })}
    description={moveText(p)}
    initialFocus="content"
    size="lg"
    dismissible={!busy}
  >
    {#if p.preview.status === "loading"}
      <div aria-busy="true" aria-label={t("mods.stack_view.checking_what_changes")}><Skeleton lines={3} /></div>
    {:else if p.preview.status === "error"}
      <Callout tone="danger" title={t("mods.stack_view.could_not_check_what_this")}>
        {qm(p.preview.message)}
        {#snippet action()}<Button size="sm" onclick={() => preview(p.draft, p.stack.target_file)}>{t("common.retry")}</Button>{/snippet}
      </Callout>
    {:else}
      <ImpactNotes impact={p.preview.data.impact} {modNames} name={(id) => blockName(p.stack, id)} />
      {#if warnings.length > 0}
        <Callout tone="warn" title={t("mods.stack_view.this_order_may_break_a")}>
          <ul class="warnings">
            {#each warnings as w (w.rule + w.text)}<li>{qm(w.text)}.</li>{/each}
          </ul>
          {#snippet action()}<Checkbox label={t("mods.stack_view.i_understand")} bind:checked={understood} disabled={busy} />{/snippet}
        </Callout>
      {/if}
    {/if}
    {#snippet footer()}
      <Button disabled={busy} onclick={() => (confirmOpen = false)}>{t("common.cancel")}</Button>
      <Button
        variant="primary"
        disabled={busy || p.preview.status !== "ready" || breaks || (warnings.length > 0 && !understood)}
        aria-busy={busy}
        onclick={apply}
      >
        {t("mods.stack_view.move_it")}
      </Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .stack-view > :global(:not(section, .empty)) {
    margin: var(--qm-space-3) var(--qm-space-4);
  }

  .stack-view > :global(.sort) {
    width: fit-content;
    max-width: calc(100% - 2 * var(--qm-space-4));
  }

  .stack-view > :global(.sort + section) {
    border-top: 1px solid var(--qm-border);
  }

  /* As many side by side as fit. */
  .stacks {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 34em), 1fr));
    gap: var(--qm-space-1) var(--qm-space-6);
    padding: var(--qm-space-1) var(--qm-space-4) var(--qm-space-2);
  }

  section {
    border-bottom: 1px solid var(--qm-border);
  }

  .file {
    margin: 0;
    padding-inline: var(--qm-space-4);
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .warnings {
    margin: 0;
    padding: 0 0 0 var(--qm-space-4);
  }
</style>
