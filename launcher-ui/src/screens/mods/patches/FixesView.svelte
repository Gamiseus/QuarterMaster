<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { Badge, Button, Callout, EmptyState, ScrollRegion, Section, Skeleton, Switch } from "../../../components/ui";
  import { call, errorText } from "../../../lib/api";
  import { commands, type FileDiff, type FixSuggestion, type FixView, type PreviewResult, type RunAs } from "../../../lib/bindings";
  import { badgeOf, canReview, couldNotCheck, patchText, provenanceText, runLastText, runLikeText, sectionOf, statusNote } from "../../../lib/patches/fixlist";
  import { fixes, legacyRemoval, NOTICE_IMPORT } from "../../../lib/stores/fixes.svelte";
  import { patchView } from "../../../lib/stores/patchview.svelte";
  import { profiles } from "../../../lib/stores/profiles.svelte";
  import DiffView from "./DiffView.svelte";
  import ExportCompatDialog from "./ExportCompatDialog.svelte";
  import FixReviewDialog from "./FixReviewDialog.svelte";
  import ImpactNotes from "./ImpactNotes.svelte";
  import RepickLineDialog from "./RepickLineDialog.svelte";
  import RunLikeDialog from "./RunLikeDialog.svelte";
  import UndoFixDialog from "./UndoFixDialog.svelte";

  interface Props {
    modNames: Record<string, string>;
    canMutate: boolean;
    /** There is room for the picked fix's code beside the list. */
    beside?: boolean;
  }

  let { modNames, canMutate, beside = false }: Props = $props();

  const view = $derived(fixes.view);
  const data = $derived(view.status === "ready" ? view.data : null);
  const list = $derived(data?.fixes ?? []);
  const attention = $derived(list.filter((f) => sectionOf(f) === "attention"));
  const working = $derived(list.filter((f) => sectionOf(f) === "working"));

  /** Suggestions put off with "Not now" (kept by the store, so a remount does not bring them back). */
  const later = $derived(fixes.later);
  const suggestions = $derived((data?.suggestions ?? []).filter((s) => !later.has(s.key)));
  let suggestionPreviews = $state<Record<string, PreviewResult | null>>({});
  /** Why a suggestion's last preview failed, by its key. */
  let previewErrors = $state<Record<string, string>>({});
  /** Bumped when a new answer lands: a preview of the old one no longer says what Apply does. */
  let previewGen = 0;
  $effect(() => {
    void data;
    untrack(() => {
      previewGen++;
      suggestionPreviews = {};
      previewErrors = {};
    });
  });

  /** Ids that tie each row's controls to its label, so a screen reader says which fix they are for. */
  const uid = $props.id();
  const labelId = (key: string) => `${uid}-${key.replace(/[^A-Za-z0-9_-]/g, (c) => `_${c.charCodeAt(0).toString(16)}`)}`;

  let importSeen = $state(false);
  /** How many earlier changes the import brought over, while its one-time notice is unseen. */
  const imported = $derived.by(() => {
    if (!data?.migrated || importSeen) return 0;
    if ((profiles.active?.notices_seen ?? []).includes(NOTICE_IMPORT)) return 0;
    return data.journal.filter((j) => j.op === "migrated").reduce((n, j) => n + j.added, 0);
  });

  /** Exports that can be undone, newest first (D71). */
  const exports = $derived(data?.migrated ? data.journal.filter((j) => j.op === "compat_export").reverse() : []);

  let undoFix = $state<FixView | null>(null);
  let undoOpen = $state(false);
  let reviewFix = $state<FixView | null>(null);
  let reviewOpen = $state(false);
  let repickFix = $state<FixView | null>(null);
  let repickOpen = $state(false);
  let runLikeFix = $state<FixView | null>(null);
  let runLikeOpen = $state(false);
  let runLikeAs = $state<RunAs>("base");
  let exportIds = $state<string[]>([]);
  let exportOpen = $state(false);
  let busy = $state(false);

  /** Kinds that can become a compatibility patch; an adjusted copy and a load order change cannot. */
  const EXPORTABLE = new Set(["disable", "order", "priority", "anchor", "stack_rule", "apply_as", "skip_hunk"]);

  function saveAsCompat(f: FixView) {
    exportIds = [f.id];
    exportOpen = true;
  }

  function askUndo(f: FixView) {
    undoFix = f;
    undoOpen = true;
  }

  function review(f: FixView) {
    reviewFix = f;
    reviewOpen = true;
  }

  function repick(f: FixView) {
    repickFix = f;
    repickOpen = true;
  }

  function runLike(f: FixView, as: RunAs = "base") {
    runLikeFix = f;
    runLikeAs = as;
    runLikeOpen = true;
  }

  /** The fix whose code shows beside the list: the picked one, or the first that has any. */
  let pickedId = $state<string | null>(null);
  const picked = $derived.by(() => {
    if (!beside) return null;
    const all = [...attention, ...working];
    return all.find((f) => f.id === pickedId) ?? all.find((f) => f.target_file) ?? null;
  });
  const file = $derived(picked?.target_file ?? null);
  let code = $state<{ status: "loading" } | { status: "ready"; data: FileDiff } | { status: "error"; message: string }>({ status: "loading" });
  $effect(() => {
    void data;
    if (!file) return;
    let stale = false;
    if (untrack(() => code.status !== "ready" || code.data.result.target_file !== file)) code = { status: "loading" };
    let timer: ReturnType<typeof setTimeout> | undefined;
    const target = file;
    const load = () =>
      call(commands.fileDiffGet(target), { expect: ["not_found"] }).then(
        (d) => {
          if (stale) return;
          if (d.status === "ready") code = { status: "ready", data: d.data };
          // The patches are still being worked out.
          else timer = setTimeout(load, 500);
        },
        (e: unknown) => {
          if (!stale) code = { status: "error", message: errorText(e) };
        },
      );
    void load();
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  });

  function show(f: FixView) {
    if (!f.patch) return;
    patchView.view = "changes";
    void patchView.openPatch(f.patch.patch_id);
  }

  async function run(write: () => Promise<unknown>) {
    busy = true;
    try {
      await write();
    } catch {
      // call() already reported it.
    } finally {
      busy = false;
    }
  }

  function dismissImport() {
    importSeen = true;
    void run(() => fixes.dismissImportNotice());
  }

  async function previewSuggestion(s: FixSuggestion) {
    const gen = previewGen;
    suggestionPreviews = { ...suggestionPreviews, [s.key]: null };
    const errors = { ...previewErrors };
    delete errors[s.key];
    previewErrors = errors;
    let r: PreviewResult | undefined;
    let failed: string | null = null;
    try {
      r = await call(commands.simulationPreview({ add_fixes: s.drafts, remove_fixes: s.removes }), { expect: ["cancelled", "conflict"] });
    } catch (e) {
      // Replaced by a newer preview, or the simulation is still running: say so; Preview tries again.
      failed = couldNotCheck(e);
    }
    if (gen !== previewGen) return;
    if (r) suggestionPreviews = { ...suggestionPreviews, [s.key]: r };
    else {
      const next = { ...suggestionPreviews };
      delete next[s.key];
      suggestionPreviews = next;
      if (failed) previewErrors = { ...previewErrors, [s.key]: failed };
    }
  }

  /** One write: undoes `removes` (each alone) and makes `drafts`, as the preview checked. */
  async function applySuggestion(s: FixSuggestion) {
    await call(commands.fixSuggestionApply(s.drafts, s.removes));
    await fixes.load();
  }

  const name = (patchId: string) => {
    for (const f of list) for (const l of [f.patch, ...f.related]) if (l && l.patch_id === patchId) return l.name ?? patchId;
    return patchId;
  };
</script>

{#snippet row(f: FixView)}
  {@const badge = badgeOf(f)}
  {@const note = statusNote(f)}
  {@const named = labelId(`fix-${f.id}`)}
  {@const removal = legacyRemoval(f)}
  {@const like = runLikeText(f, modNames)}
  {@const last = runLastText(f)}
  <li>
    <article class={["fix", { picked: picked?.id === f.id }]} aria-label={qm(f.label)}>
      <div class="top">
        {#if beside && f.target_file}
          <button type="button" class="label pick" id={named} aria-pressed={picked?.id === f.id} onclick={() => (pickedId = f.id)}>{qm(f.label)}</button>
        {:else}
          <span class="label" id={named}>{qm(f.label)}</span>
        {/if}
        <Badge tone={badge.tone}>{badge.text}</Badge>
      </div>
      {#if f.target_file || f.patch}
        <p class="where">
          {#if f.target_file}<code>{f.target_file}</code>{/if}{#if f.target_file && f.patch}{", "}{/if}{#if f.patch}{patchText(f.patch)}{/if}
        </p>
      {/if}
      <p class="qm-muted small">{provenanceText(f)}</p>
      {#if note}<p class="small">{note}</p>{/if}
      {#if f.fallback_text}<p class="small">{qm(f.fallback_text)}</p>{/if}
      <div class="actions">
        {#if !f.legacy}
          <Button size="sm" aria-describedby={named} disabled={!canMutate || busy} onclick={() => askUndo(f)}>{t("common.undo_more")}</Button>
        {:else if removal}
          <!-- A row from before the fix list: taken out with the command that made it (D38). -->
          <Button size="sm" aria-describedby={named} disabled={!canMutate || busy} onclick={() => run(() => fixes.removeLegacy(f))}>{removal.text}</Button>
        {/if}
        {#if f.patch}
          <Button size="sm" variant="ghost" aria-describedby={named} onclick={() => show(f)}>{t("mods.fixes_view.show_in_file")}</Button>
        {/if}
        {#if canReview(f)}
          <Button size="sm" aria-describedby={named} disabled={!canMutate || busy} onclick={() => review(f)}>{t("common.review_more")}</Button>
        {/if}
        {#if like}
          <!-- An older copy runs after every mod's patches; this runs it as its base mod (D58). -->
          <Button size="sm" aria-describedby={named} disabled={!canMutate || busy} onclick={() => runLike(f)}>{like}...</Button>
        {:else if last}
          <!-- A copy switched to its mod can go back to running after every mod's patches. -->
          <Button size="sm" aria-describedby={named} disabled={!canMutate || busy} onclick={() => runLike(f, "legacy")}>{last}...</Button>
        {/if}
        <!-- A load order change cannot be paused; one paused before can still resume. -->
        {#if !f.legacy && (f.kind !== "mod_order" || f.paused)}
          <Switch
            label={t("mods.fixes_view.pause")}
            aria-describedby={named}
            checked={f.paused}
            disabled={!canMutate || busy}
            onCheckedChange={(v: boolean) => run(() => fixes.setPaused(f.id, v))}
          />
        {/if}
        {#if !f.legacy && EXPORTABLE.has(f.kind)}
          <Button
            size="sm"
            variant="ghost"
            aria-describedby={named}
            disabled={!canMutate || busy || !f.can_export}
            title={qm(f.export_blocked_reason) ?? undefined}
            onclick={() => saveAsCompat(f)}>{t("mods.fixes_view.save_compat")}</Button
          >
        {/if}
      </div>
    </article>
  </li>
{/snippet}

<div class="fixes-view" aria-busy={fixes.refreshing}>
<ScrollRegion class="list" label={t("mods.patches_tab.fixes")}>
  {#if view.status === "loading"}
    <div aria-busy="true" aria-label={t("mods.fixes_view.loading_fixes")}><Skeleton lines={5} /></div>
  {:else if view.status === "error"}
    <Callout tone="danger" title={t("mods.fixes_view.could_not_load_the_fixes")}>
      {qm(view.message)}
      {#snippet action()}<Button size="sm" onclick={() => fixes.load().catch(() => {})}>{t("common.retry")}</Button>{/snippet}
    </Callout>
  {:else if data}
    {#if imported > 0}
      <Callout tone="info">
        {t("mods.fixes_view.imported", { count: imported })}
        {#snippet action()}<Button size="sm" disabled={busy} onclick={dismissImport}>{t("mods.fixes_view.got_it")}</Button>{/snippet}
      </Callout>
    {/if}
    {#if !data.migrated && data.migration_error}
      <Callout tone="warn" title={t("mods.fixes_view.your_earlier_fixes_could_not")}>
        {data.migration_error}
        {#snippet action()}
          <Button size="sm" disabled={!canMutate || busy} onclick={() => run(() => fixes.retryImport())}>{t("mods.fixes_view.retry_import")}</Button>
        {/snippet}
      </Callout>
    {/if}
    {#if !data.migrated && list.length > 0}
      <p class="qm-muted small">
        {t("mods.fixes_view.these_are_changes_you_made")}
      </p>
    {/if}
    {#if data.unreadable_fixes > 0}
      <p class="qm-muted small">
        {t("mods.fixes_view.unreadable", { count: data.unreadable_fixes })}
      </p>
    {/if}

    {#if data.plan_note}
      <p class="qm-muted small">{data.plan_note}</p>
    {/if}

    {#if data.suggestions_pending}
      <p class="qm-muted small" role="status">{t("mods.fixes_view.checking_for_suggested_fixes")}</p>
    {:else if data.suggestions_note}
      <p class="qm-muted small">{qm(data.suggestions_note)}</p>
    {/if}

    {#if list.length === 0 && suggestions.length === 0}
      <EmptyState title={t("mods.fixes_view.no_fixes_in_this_profile")} body={t("mods.fixes_view.empty_text")} />
    {:else}
      {#if attention.length > 0}
        <Section title={t("mods.fixes_view.needs_your_attention")} flush>
          <ul class="rows" aria-label={t("mods.fixes_view.fixes_that_need_your_attention")}>
            {#each attention as f (f.id)}{@render row(f)}{/each}
          </ul>
        </Section>
      {/if}
      {#if suggestions.length > 0}
        <Section title={t("mods.fixes_view.suggested")} flush>
          <ul class="rows" aria-label={t("mods.fixes_view.suggested_fixes")}>
            {#each suggestions as s (s.key)}
              {@const p = suggestionPreviews[s.key]}
              {@const failed = previewErrors[s.key]}
              {@const about = s.fix_id ? list.find((f) => f.id === s.fix_id) : undefined}
              {@const named = labelId(`suggestion-${s.key}`)}
              <li>
                <article class="fix" aria-label={qm(s.label)}>
                  <div class="top">
                    <span class="label" id={named}>{qm(s.label)}</span>
                  </div>
                  {#if p}<ImpactNotes impact={p.impact} {modNames} {name} />{/if}
                  {#if failed && p === undefined}<p class="small failed" role="alert">{failed}</p>{/if}
                  <div class="actions">
                    {#if s.kind === "rebind"}
                      <!-- Nothing to apply: the user checks the fix itself. -->
                      {#if about}
                        <Button size="sm" aria-describedby={named} disabled={!canMutate || busy} onclick={() => review(about)}>{t("common.review_more")}</Button>
                      {/if}
                    {:else}
                      <Button size="sm" aria-describedby={named} disabled={p === null} onclick={() => previewSuggestion(s)}>{p === null ? t("common.checking") : t("mods.fixes_view.preview")}</Button>
                      <Button
                        size="sm"
                        variant="primary"
                        aria-describedby={named}
                        disabled={!canMutate || busy || !p || p.impact.breaks_file}
                        onclick={() => run(() => applySuggestion(s))}>{t("common.apply")}</Button
                      >
                    {/if}
                    <Button size="sm" variant="ghost" aria-describedby={named} onclick={() => fixes.putOff(s.key)}>{t("mods.fixes_view.not_now")}</Button>
                  </div>
                </article>
              </li>
            {/each}
          </ul>
        </Section>
      {/if}
      {#if working.length > 0}
        <Section title={t("mods.fixes_view.working")} flush>
          <ul class="rows" aria-label={t("mods.fixes_view.working_fixes")}>
            {#each working as f (f.id)}{@render row(f)}{/each}
          </ul>
        </Section>
      {/if}
    {/if}
    {#if exports.length > 0}
      <Section title={t("mods.fixes_view.saved_as_compatibility_patches")} flush>
        <ul class="rows" aria-label={t("mods.fixes_view.saved_as_compatibility_patches")}>
          {#each exports as j (j.at)}
            {@const named = labelId(`step-${j.at}`)}
            <li>
              <article class="fix" aria-label={qm(j.label)}>
                <div class="top"><span class="label" id={named}>{qm(j.label)}</span></div>
                <p class="where qm-muted">{t("mods.fixes_view.moved_into_mod", { count: j.removed })}</p>
                <div class="actions">
                  <Button size="sm" aria-describedby={named} disabled={!canMutate || busy} onclick={() => run(() => fixes.askJournalUndo(j.at))}>{t("common.undo_more")}</Button>
                </div>
              </article>
            </li>
          {/each}
        </ul>
      </Section>
    {/if}
  {/if}
</ScrollRegion>
{#if file}
  <section class="code" aria-label={t("mods.patches_tab.file_changes")}>
    <p class="qm-band path">{file}</p>
    {#if code.status === "loading"}
      <div class="pad" aria-busy="true" aria-label={t("mods.patches_tab.loading_the_file")}><Skeleton lines={8} /></div>
    {:else if code.status === "error"}
      <p class="pad small qm-muted" role="note">{qm(code.message)}</p>
    {:else}
      <DiffView diff={code.data} {modNames} focusPatch={picked?.patch?.patch_id ?? null} flush />
    {/if}
  </section>
{/if}
</div>

<UndoFixDialog bind:open={undoOpen} fix={undoFix} {modNames} />
<FixReviewDialog bind:open={reviewOpen} fix={reviewFix} {canMutate} onundo={askUndo} onrepick={repick} />
<RepickLineDialog bind:open={repickOpen} fix={repickFix} {modNames} {canMutate} />
<RunLikeDialog bind:open={runLikeOpen} fix={runLikeFix} {modNames} runAs={runLikeAs} />
<ExportCompatDialog bind:open={exportOpen} fixIds={exportIds} {canMutate} />

<style>
  .fixes-view {
    display: flex;
    flex: 1;
    min-height: 0;
  }

  .fixes-view > :global(.list) {
    flex: 5 1 0;
    min-width: 0;
    padding-bottom: var(--qm-space-4);
  }

  .fixes-view > :global(.list > :not(.empty)) {
    margin: var(--qm-space-3) var(--qm-space-4) 0;
  }

  .code {
    display: flex;
    flex: 6 1 0;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-left: 1px solid var(--qm-border);
  }

  .code > :global(.diff-view) {
    flex: 1;
  }

  .path {
    overflow-wrap: anywhere;
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }

  .pad {
    padding: var(--qm-space-3) var(--qm-space-4);
  }

  p {
    margin: 0;
  }

  .small {
    font-size: var(--qm-text-13);
  }

  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .rows > li + li {
    border-top: 1px solid var(--qm-border);
  }

  .fix {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
    padding: var(--qm-space-2) var(--qm-space-3);
  }

  .fix.picked {
    background: var(--qm-raised);
  }

  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 var(--qm-space-3);
  }

  .label {
    font-size: var(--qm-text-13);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .pick {
    padding: 0;
    border: 0;
    background: none;
    color: var(--qm-text);
    font-family: inherit;
    text-align: left;
  }

  .pick:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .where {
    font-size: var(--qm-text-13);
    overflow-wrap: anywhere;
  }

  .where code {
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }

  .failed {
    color: var(--qm-warn);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
    margin-top: var(--qm-space-1);
  }
</style>
