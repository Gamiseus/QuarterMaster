<script lang="ts">
  import { qm, t } from "../lib/i18n.svelte";
  import type { LoadError } from "../lib/bindings";
  import { diagnosticKey, type FixAction } from "../lib/modlist/fixes";
  import { isModuleCompileError } from "../lib/patches/explain";
  import { foldConflicts } from "../lib/patches/groups";
  import { loadOrder } from "../lib/stores/loadorder.svelte";
  import { prelaunch } from "../lib/stores/prelaunch.svelte";
  import { mods } from "../lib/stores/mods.svelte";
  import { resolver } from "../lib/stores/resolver.svelte";
  import { lineRules } from "../lib/stores/linerules.svelte";
  import { stacking } from "../lib/stores/stacking.svelte";
  import { openFixes } from "../screens/mods/mods-view.svelte";
  import { app } from "../lib/stores/app.svelte";
  import LineRulesNotice from "../screens/mods/patches/LineRulesNotice.svelte";
  import StackingNotice from "../screens/mods/patches/StackingNotice.svelte";
  import FailureGroupRow from "../screens/mods/patches/FailureGroupRow.svelte";
  import FixButton from "./FixButton.svelte";
  import { Button, Dialog } from "./ui";

  const errors = $derived(loadOrder.errors);
  const sim = $derived(loadOrder.simulation);
  /** Error conflicts (broken patches, files that do not compile), each with Resolve. */
  const broken = $derived(sim.status === "ready" ? sim.data.conflicts.filter((c) => c.severity === "error") : []);
  /** Failures caused by another patch fold under it (G10). */
  const brokenRows = $derived(foldConflicts(broken, sim.status === "ready" ? (sim.data.failure_groups ?? []) : []));

  function resolve(id: string) {
    prelaunch.open = false;
    resolver.show(id);
  }

  const modNames = $derived({ qm_glue: t("common.your_adjustments"), ...Object.fromEntries((mods.list.status === "ready" ? mods.list.data : []).map((m) => [m.id, m.name])) } as Record<string, string>);
  const modName = (id: string) => modNames[id] ?? id;
  const blocked = $derived(prelaunch.blocked);
  const planError = $derived(prelaunch.planError);
  const loadErrors = $derived(prelaunch.loadErrors);
  const waiting = $derived(prelaunch.waiting);
  const fixWarnings = $derived(prelaunch.fixWarnings);
  const saveMods = $derived(prelaunch.saveMods);

  const description = $derived(
    !blocked
      ? prelaunch.notice
        ? t("components.pre_launch_dialog.why_notice")
        : fixWarnings.length > 0
          ? t("components.pre_launch_dialog.why_fixes")
          : t("components.pre_launch_dialog.why_save_mods")
      : planError !== null
      ? t("components.pre_launch_dialog.why_plan")
      : prelaunch.compileErrors.length > 0
        ? prelaunch.compileErrors.every(isModuleCompileError)
          ? t("components.pre_launch_dialog.why_module_compile")
          : t("components.pre_launch_dialog.why_file_compile")
        : prelaunch.abortedFiles.length > 0
          ? t("components.pre_launch_dialog.why_aborted")
          : loadErrors.length > 0 && errors.length === 0
            ? t("components.pre_launch_dialog.why_load_errors")
            : t("components.pre_launch_dialog.why_errors"),
  );

  // The dialog only makes sense while something blocks a launch (it may clear while it is open),
  // while it shows the stacking notice, or while fixes need a look.
  $effect(() => {
    if (!prelaunch.blocked && !prelaunch.notice && prelaunch.fixWarnings.length === 0 && prelaunch.saveMods.length === 0) prelaunch.open = false;
  });
  $effect(() => {
    if (!prelaunch.open) prelaunch.notice = false;
  });

  /** A fix that opened another view (the catalog, a mod's load order) closes the dialog to show it. */
  function fixed(action: FixAction) {
    if (action.kind === "browse" || action.kind === "open") prelaunch.open = false;
  }

  function launchAnyway() {
    const shown = prelaunch.notice;
    prelaunch.open = false;
    void prelaunch.launch(false, shown);
  }

  function reviewFixes() {
    prelaunch.open = false;
    openFixes();
  }

  function openSaves() {
    prelaunch.open = false;
    void app.goTo("launcher", "saves");
  }

  function launchWithoutMods() {
    prelaunch.open = false;
    void prelaunch.launch(true);
  }

  /** "GCore: <why>", plus the mods skipped because they require it. */
  function loadErrorText(e: LoadError): string {
    const name = e.mod_id || e.folder;
    const also = e.skipped_dependents ?? [];
    const tail = also.length > 0 ? " " + t("components.pre_launch_dialog.also_off", { mods: also.join(", ") }) : "";
    return `${name}: ${qm(e.message)}.${tail}`;
  }
</script>

<Dialog
  bind:open={prelaunch.open}
  title={blocked ? t("components.pre_launch_dialog.title_blocked") : t("components.pre_launch_dialog.title")}
  {description}
  initialFocus="content"
>
  {#if prelaunch.notice && stacking.unseen}
    <StackingNotice {modNames} canMutate={prelaunch.canLaunch} />
  {:else if prelaunch.notice && !blocked}
    <p class="note">{t("components.pre_launch_dialog.shared_lines", { mode: stacking.mode === "legacy" ? t("common.stacking_legacy") : stacking.mode === "load_order" ? t("common.stacking_load_order") : t("common.stacking_dependencies") })}</p>
  {/if}
  {#if prelaunch.notice && lineRules.showNotice}
    <LineRulesNotice canMutate={prelaunch.canLaunch} />
  {/if}
  {#if planError !== null}
    <p class="conflicts-title">{t("components.pre_launch_dialog.load_order_file")}</p>
    <ul class="errors">
      <li><span class="message">{planError}</span></li>
    </ul>
  {/if}
  {#if loadErrors.length > 0}
    <p class="conflicts-title">{t("components.pre_launch_dialog.mods_that_could_not_be")}</p>
    <ul class="errors">
      {#each loadErrors as e, i (`${e.folder}:${i}`)}
        <li><span class="message">{loadErrorText(e)}</span></li>
      {/each}
    </ul>
    {#if planError === null}
      <p class="note">{t("components.pre_launch_dialog.launch_anyway_starts_the_game")}</p>
    {/if}
  {/if}
  {#if errors.length > 0}
  <ul class="errors">
    {#each errors as d, i (`${diagnosticKey(d)}:${i}`)}
      <li>
        <div class="row">
          <span class="message">{qm(d.message)}</span>
          <FixButton diagnostic={d} onfixed={fixed} />
        </div>
      </li>
    {/each}
  </ul>
  {/if}
  {#if broken.length > 0}
    <p class="conflicts-title">{t("components.pre_launch_dialog.patch_conflicts")}</p>
    <ul class="errors">
      {#each brokenRows as r (r.kind === "one" ? r.conflict.id : `group:${r.group.target_file}:${r.group.root}`)}
        <li>
          {#if r.kind === "one"}
            <div class="row">
              <span class="message">{qm(r.conflict.description)}</span>
              <Button size="sm" onclick={() => resolve(r.conflict.id)}>{t("common.resolve")}</Button>
            </div>
          {:else}
            <FailureGroupRow row={r} {modName} onresolve={resolve} />
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if fixWarnings.length > 0}
    <p class="conflicts-title">{t("components.pre_launch_dialog.fixes")}</p>
    <div class="row">
      <ul class="notes" aria-label={t("components.pre_launch_dialog.fixes_to_review")}>
        {#each fixWarnings as line (line)}<li>{line}</li>{/each}
      </ul>
      <Button size="sm" onclick={reviewFixes}>{t("components.pre_launch_dialog.review_fixes")}</Button>
    </div>
  {/if}
  {#if saveMods.length > 0}
    <p class="conflicts-title">{t("components.pre_launch_dialog.save_slot")}</p>
    <div class="row">
      <p class="note" aria-label={t("components.pre_launch_dialog.save_slot_warning")}>
        {t("components.pre_launch_dialog.save_mods", { count: saveMods.length, mods: saveMods.map(modName).join(", ") })}
      </p>
      <Button size="sm" onclick={openSaves}>{t("components.pre_launch_dialog.save_slots")}</Button>
    </div>
  {/if}
  {#if waiting.length > 0}
    <p class="conflicts-title">{t("components.pre_launch_dialog.waiting")}</p>
    <ul class="notes" aria-label={t("components.pre_launch_dialog.waiting_adjusted_copies")}>
      {#each waiting as note, i (`${note}:${i}`)}<li>{note}</li>{/each}
    </ul>
  {/if}
  {#snippet footer()}
    {#if !blocked}
      <Button variant="primary" disabled={!prelaunch.canLaunch} onclick={launchAnyway}>{t("components.pre_launch_dialog.launch")}</Button>
      <Button onclick={() => (prelaunch.open = false)}>{t("common.cancel")}</Button>
    {:else}
      {#if planError !== null}
        <Button disabled={!prelaunch.canLaunch} onclick={launchWithoutMods}>{t("components.pre_launch_dialog.launch_without_mods")}</Button>
      {:else}
        <Button disabled={!prelaunch.canLaunch} onclick={launchAnyway}>{t("components.pre_launch_dialog.launch_anyway")}</Button>
      {/if}
      <Button variant="primary" onclick={() => (prelaunch.open = false)}>{t("common.cancel")}</Button>
    {/if}
  {/snippet}
</Dialog>

<style>
  .errors {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    margin: 0;
    padding: 0 0 0 var(--qm-space-4);
    color: var(--qm-danger);
  }

  .errors li {
    color: var(--qm-text);
  }

  /* A flex li would lose its list marker, so the row is an inner element. */
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--qm-space-3);
  }

  .errors li::marker {
    color: var(--qm-danger);
  }
  .conflicts-title {
    margin: var(--qm-space-3) 0 var(--qm-space-1);
    font-weight: 600;
  }
  .notes {
    margin: 0;
    padding: 0 0 0 var(--qm-space-4);
    color: var(--qm-text-muted);
  }
  .note {
    margin: var(--qm-space-2) 0 0;
    color: var(--qm-text-muted);
  }
</style>
