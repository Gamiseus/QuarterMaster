<script lang="ts">
  import { qm, t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { Button, Callout, Dialog, Skeleton } from "../../components/ui";
  import { call, errorText } from "../../lib/api";
  import {
    commands,
    type BisectView,
    type GameStatus,
    type PreviewResult,
    type RunEntry,
    type TrialResult,
    type TrialSuspect,
    type UndoPreview,
  } from "../../lib/bindings";
  import {
    searchSteps,
    finishedTest,
    foundCandidate,
    keepOffLabel,
    openSearch,
    readTest,
    remainingLabels,
    modsNextNote,
    searchEndText,
    searchModsNext,
    searchSources,
    testCount,
    testSteps,
  } from "../../lib/diagnostics/safelaunch";
  import { app } from "../../lib/stores/app.svelte";
  import { diagnostics } from "../../lib/stores/diagnostics.svelte";
  import { fixes } from "../../lib/stores/fixes.svelte";
  import { game } from "../../lib/stores/game.svelte";
  import { loadOrder } from "../../lib/stores/loadorder.svelte";
  import { mods } from "../../lib/stores/mods.svelte";
  import { profiles } from "../../lib/stores/profiles.svelte";
  import { saves } from "../../lib/stores/saves.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";
  import ImpactNotes from "../mods/patches/ImpactNotes.svelte";

  interface Props {
    open?: boolean;
    /** The run that crashed. */
    run: RunEntry | null;
  }

  let { open = $bindable(false), run }: Props = $props();

  /** `search` is the bisect (D68 step 2); the others are the single suspect test. */
  type Phase = "intro" | "running" | "ask" | "result" | "search";
  type Verdict = "fine" | "crashed" | "stopped" | "failed";

  const SAVE_NOTE = $derived(t("diagnostics.safe_launch_dialog.save_note"));
  /** Suspects named in the search before the rest are counted. */
  const SHOWN_SUSPECTS = 6;

  let phase = $state<Phase>("intro");
  /** undefined while it loads. */
  let suspect = $state<TrialSuspect | null | undefined>(undefined);
  let preview = $state<PreviewResult | null>(null);
  let previewError = $state<string | null>(null);
  let launchError = $state<string | null>(null);
  let launching = $state(false);
  let test = $state<RunEntry | null>(null);
  let verdict = $state<Verdict | null>(null);
  let failReason = $state<string | null>(null);
  /** The test ran, but cleaning up after it failed. */
  let cleanupNote = $state<string | null>(null);
  let applying = $state(false);
  let applied = $state(false);
  let undo = $state<UndoPreview | null>(null);
  let restoreAsked = $state(false);
  let restored = $state(false);
  /** The search, its next test's preview, and the preview of keeping the found cause off. */
  let search = $state<BisectView | null>(null);
  let searchNote = $state<string | null>(null);
  let searchPreview = $state<PreviewResult | null>(null);
  let searchError = $state<string | null>(null);
  let searchBusy = $state(false);
  let culpritPreview = $state<PreviewResult | null>(null);
  let token = 0;
  /** The game status a finished search test was read for, so each run is read once. */
  let readFor: GameStatus | null = null;

  const profileId = $derived(profiles.activeSummary?.id ?? profiles.active?.id ?? null);
  const modNames = $derived(mods.list.status === "ready" ? Object.fromEntries(mods.list.data.map((m) => [m.id, m.name])) : {});
  const found = $derived(search ? foundCandidate(search) : null);
  /** What the result's fix buttons act on: the tested suspect, or the cause the search found. */
  const target = $derived(phase === "search" ? (found?.suspect ?? null) : (suspect ?? null));
  const targetPreview = $derived(phase === "search" ? culpritPreview : preview);
  /** The suspect patch by its name in the impact notes. */
  const name = (patchId: string) => (target?.kind === "patch" && target.id === patchId ? target.name : patchId);
  const crashMessage = $derived(run?.message ?? null);
  /** A load error is not a crash: Health says the game did not load everything. */
  const heading = $derived.by(() => {
    const loadError = run?.outcome === "load_error";
    if (crashMessage) return t(loadError ? "diagnostics.safe_launch_dialog.lead_load_error_msg" : "diagnostics.safe_launch_dialog.lead_crash_msg", { message: qm(crashMessage) });
    return t(loadError ? "diagnostics.safe_launch_dialog.lead_load_error" : "diagnostics.safe_launch_dialog.lead_crash");
  });
  /** Why nothing is named: a native crash (or a load error) leaves no crash report. */
  const nothingNamed = $derived(
    run && run.crashes.length === 0
      ? t("diagnostics.safe_launch_dialog.no_report")
      : t("diagnostics.safe_launch_dialog.report_names_nothing"),
  );
  const canLaunch = $derived(
    app.startupDone && !game.isBusy && !launching && suspect != null && preview !== null && !preview.impact.breaks_file,
  );
  const canSearch = $derived(app.startupDone && !game.isBusy && !searchBusy && run !== null);
  const searchRunning = $derived(search?.running === true);
  const canLaunchSearch = $derived(
    app.startupDone && !game.isBusy && !launching && !searchBusy && search !== null && search.end === null && !search.running && !search.ask &&
      searchPreview !== null && !searchPreview.impact.breaks_file,
  );
  const backup = $derived.by(() => {
    if (phase === "search") {
      return search?.save_slot_id && search.save_backup_id ? { slot: search.save_slot_id, id: search.save_backup_id } : null;
    }
    return test?.trial?.save_slot_id && test.trial.save_backup_id ? { slot: test.trial.save_slot_id, id: test.trial.save_backup_id } : null;
  });
  const shownSuspects = $derived(search ? remainingLabels(search) : []);

  function reset() {
    phase = "intro";
    suspect = undefined;
    preview = null;
    previewError = null;
    launchError = null;
    launching = false;
    test = null;
    verdict = null;
    failReason = null;
    cleanupNote = null;
    applying = false;
    applied = false;
    undo = null;
    restoreAsked = false;
    restored = false;
    search = null;
    searchNote = null;
    searchPreview = null;
    searchError = null;
    searchBusy = false;
    culpritPreview = null;
    readFor = null;
  }

  const capitalize = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
  /** A fix by its label, as the undo lists name them. */
  const fixLabel = (id: string) => qm(fixes.list.find((f) => f.id === id)?.label) ?? id;

  // Each opening picks up a running search, or reads the suspect and previews the test again.
  $effect(() => {
    if (!open || !run) return;
    const mine = ++token;
    const crash = run.crashes[0] ?? null;
    reset();
    const pid = untrack(() => profileId);
    diagnostics
      .bisectGet()
      .then((status) => {
        if (mine !== token) return;
        const going = openSearch(status, pid);
        if (going) {
          phase = "search";
          return showSearch(going);
        }
        searchNote = status.note;
        return readSuspect(mine, crash);
      })
      .catch(() => {
        if (mine === token) return readSuspect(mine, crash);
      });
  });

  async function readSuspect(mine: number, crash: string | null) {
    if (crash === null) {
      suspect = null;
      return;
    }
    try {
      const s = await diagnostics.suspect(crash);
      if (mine !== token) return;
      suspect = s;
      if (!s) return;
      const p = await diagnostics.trialPreview(s.changes);
      if (mine === token) preview = p;
    } catch (e) {
      if (mine !== token) return;
      if (suspect === undefined) suspect = null;
      previewError = errorText(e);
    }
  }

  /** Previews the suspect's test again, after a preview that failed. */
  async function retryPreview() {
    const s = suspect;
    if (!s) return;
    const mine = token;
    previewError = null;
    preview = null;
    try {
      const p = await diagnostics.trialPreview(s.changes);
      if (mine === token) preview = p;
    } catch (e) {
      if (mine === token) previewError = errorText(e);
    }
  }

  async function launch() {
    if (!suspect || !canLaunch) return;
    launching = true;
    launchError = null;
    try {
      await game.launchTrial({ changes: suspect.changes, label: suspect.label });
      phase = "running";
    } catch (e) {
      launchError = errorText(e);
    } finally {
      launching = false;
    }
  }

  // The test ends when the game is no longer busy: read its run from the log.
  $effect(() => {
    if (phase !== "running" || game.isBusy) return;
    const stage = game.status.stage;
    void finish(stage.stage === "failed" ? stage.reason : null);
  });

  async function finish(failed: string | null) {
    const mine = token;
    const id = profileId;
    let found: RunEntry | null = null;
    if (id) {
      try {
        found = finishedTest(await diagnostics.runs(id), run?.run_id ?? null);
      } catch {
        // call() already showed the error.
      }
    }
    if (mine !== token || phase !== "running") return;
    test = found;
    // A run with an outcome ran, even when cleaning up after it failed.
    const ran = found !== null && found.outcome !== "unknown";
    if (failed !== null && !ran) {
      failReason = failed;
      verdict = "failed";
      phase = "result";
      return;
    }
    cleanupNote = failed;
    const reading = found ? readTest(found, run?.outcome ?? null) : "ask";
    if (reading === "ask") {
      phase = "ask";
    } else {
      verdict = reading;
      phase = "result";
    }
  }

  function answer(v: Verdict) {
    verdict = v;
    phase = "result";
  }

  // ---- The search (D68 step 2) ----

  /** Shows `v` and loads what its next step needs: the next test's preview, or the found cause's. */
  async function showSearch(v: BisectView) {
    search = v;
    searchError = null;
    if (v.end === null && !v.running && !v.ask) await checkNext();
    else if (v.end === "found") await previewCulprit();
  }

  async function startSearch() {
    if (!run || !canSearch) return;
    const mine = token;
    searchBusy = true;
    searchError = null;
    try {
      const v = await diagnostics.bisectStart(run.run_id);
      if (mine !== token) return;
      phase = "search";
      applied = false;
      undo = null;
      restoreAsked = false;
      restored = false;
      await showSearch(v);
    } catch (e) {
      if (mine === token) launchError = errorText(e);
    } finally {
      searchBusy = false;
    }
  }

  /** Picks the next test and previews it; the service skips tests that would break a file. */
  async function checkNext() {
    const mine = token;
    searchBusy = true;
    searchPreview = null;
    searchError = null;
    try {
      const r = await diagnostics.bisectPreview();
      if (mine !== token) return;
      search = r.bisect;
      searchPreview = r.preview;
      if (r.bisect.end === "found") await previewCulprit();
    } catch (e) {
      if (mine === token) searchError = errorText(e);
    } finally {
      if (mine === token) searchBusy = false;
    }
  }

  async function previewCulprit() {
    const mine = token;
    const c = search ? foundCandidate(search) : null;
    if (!c) return;
    culpritPreview = null;
    searchError = null;
    try {
      const p = await diagnostics.trialPreview(c.suspect.changes);
      if (mine === token) culpritPreview = p;
    } catch (e) {
      if (mine === token) searchError = errorText(e);
    }
  }

  async function launchSearchTest() {
    if (!canLaunchSearch) return;
    const mine = token;
    launching = true;
    searchError = null;
    try {
      await game.launchBisect();
      const status = await diagnostics.bisectGet();
      if (mine === token && status.bisect) search = status.bisect;
    } catch (e) {
      if (mine !== token) return;
      searchError = errorText(e);
      // A refused split is skipped by the service: pick the next one.
      const status = await diagnostics.bisectGet().catch(() => null);
      if (mine === token && status?.bisect) await showSearch(status.bisect);
    } finally {
      launching = false;
    }
  }

  // A search test ends when the game is no longer busy: the service has read its run.
  $effect(() => {
    const st = game.status;
    if (phase !== "search" || !searchRunning || game.isBusy) return;
    untrack(() => {
      if (readFor === st) return;
      readFor = st;
      void refreshSearch();
    });
  });

  async function refreshSearch() {
    const mine = token;
    try {
      const status = await diagnostics.bisectGet();
      if (mine !== token) return;
      if (status.bisect) await showSearch(status.bisect);
    } catch (e) {
      if (mine === token) searchError = errorText(e);
    }
  }

  async function answerSearch(result: TrialResult) {
    const mine = token;
    searchBusy = true;
    try {
      const v = await diagnostics.bisectAnswer(result);
      if (mine === token) await showSearch(v);
    } catch {
      // call() already showed the error.
    } finally {
      if (mine === token) searchBusy = false;
    }
  }

  async function stopSearch() {
    const mine = token;
    searchBusy = true;
    try {
      const v = await diagnostics.bisectStop();
      if (mine === token) search = v;
    } catch {
      // call() already showed the error.
    } finally {
      if (mine === token) searchBusy = false;
    }
  }

  // ---- The fix path, for the tested suspect or the found cause ----

  async function keepOff() {
    const s = target;
    if (!s) return;
    applying = true;
    try {
      if (s.kind === "fix") await fixes.setPaused(s.id, true);
      else if (s.kind === "patch") await loadOrder.whileChanging(() => call(commands.patchSetEnabled(s.id, false)));
      else await loadOrder.whileChanging(() => call(commands.modsSetEnabled([s.id], false)));
      applied = true;
      toasts.info(t("diagnostics.safe_launch_dialog.kept_off", { name: s.label, profile: profiles.active?.name ?? t("diagnostics.safe_launch_dialog.the_profile") }));
    } catch {
      // call() already showed the error.
    } finally {
      applying = false;
    }
  }

  async function askUndo() {
    if (!target) return;
    applying = true;
    try {
      undo = await fixes.undoPreview(target.id);
    } catch (e) {
      toasts.error(errorText(e));
    } finally {
      applying = false;
    }
  }

  async function confirmUndo() {
    const s = target;
    if (!s || !undo) return;
    applying = true;
    try {
      await fixes.undo(s.id, undo.also_undoes.length > 0 || undo.asks.length > 0);
      applied = true;
      undo = null;
      toasts.info(t("diagnostics.safe_launch_dialog.undid", { name: s.label }));
    } catch {
      // The store showed the error.
    } finally {
      applying = false;
    }
  }

  async function restore() {
    if (!backup) return;
    applying = true;
    try {
      await saves.restore(backup.slot, backup.id);
      restored = true;
      restoreAsked = false;
      toasts.info(phase === "search" ? t("diagnostics.safe_launch_dialog.restored_tests") : t("diagnostics.safe_launch_dialog.restored_test"));
    } catch {
      // call() already showed the error.
    } finally {
      applying = false;
    }
  }
</script>

{#snippet fixPath(s: TrialSuspect, impact: PreviewResult | null)}
  {#if !applied}
    {#if impact}
      <ImpactNotes impact={impact.impact} {modNames} {name} />
    {:else}
      <div aria-busy="true" aria-label={t("diagnostics.safe_launch_dialog.checking_the_change")}><Skeleton lines={2} /></div>
    {/if}
    {#if undo}
      <p>{t("diagnostics.safe_launch_dialog.undoing_the_fix_does_this")}</p>
      <ImpactNotes impact={undo.impact} {modNames} {name} />
      {#if undo.also_undoes.length > 0}
        <p>{t("diagnostics.safe_launch_dialog.also_undoes_because_it_was")}</p>
        <ul class="list" aria-label={t("diagnostics.safe_launch_dialog.also_undone")}>
          {#each undo.also_undoes as id (id)}<li>{fixLabel(id)}</li>{/each}
        </ul>
      {/if}
      {#if undo.asks.length > 0}
        <p>{t("diagnostics.safe_launch_dialog.you_changed_this_since_undo")}</p>
        <ul class="list" aria-label={t("diagnostics.safe_launch_dialog.left_as_it_is")}>
          {#each undo.asks as ask (ask)}<li>{qm(ask)}</li>{/each}
        </ul>
      {/if}
    {/if}
    <div class="row">
      {#if undo}
        <Button variant="primary" disabled={applying} onclick={confirmUndo}>{t("diagnostics.safe_launch_dialog.undo_the_fix_2")}</Button>
        <Button disabled={applying} onclick={() => (undo = null)}>{t("common.back")}</Button>
      {:else}
        <Button variant="primary" disabled={applying || !impact || impact.impact.breaks_file} onclick={keepOff}>{keepOffLabel(s)}</Button>
        {#if s.kind === "fix"}
          <Button disabled={applying} onclick={askUndo}>{t("diagnostics.safe_launch_dialog.undo_the_fix")}</Button>
        {/if}
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet restoreOffer(label: string)}
  {#if backup && !restored}
    {#if restoreAsked}
      <p>{phase === "search" ? t("diagnostics.safe_launch_dialog.restore_ask_tests") : t("diagnostics.safe_launch_dialog.restore_ask_test")}</p>
      <div class="row">
        <Button variant="danger" disabled={applying} onclick={restore}>{t("diagnostics.safe_launch_dialog.restore_save")}</Button>
        <Button disabled={applying} onclick={() => (restoreAsked = false)}>{t("diagnostics.safe_launch_dialog.keep_the_save")}</Button>
      </div>
    {:else}
      <div class="row">
        <Button disabled={applying || game.isBusy} onclick={() => (restoreAsked = true)}>{label}</Button>
      </div>
    {/if}
  {/if}
{/snippet}

<!-- A single test's result lives only here, so the dialog stays open while the test runs. -->
<Dialog bind:open title={t("diagnostics.safe_launch_dialog.find_the_cause")} size="lg" dismissible={!launching && !applying && phase !== "running"}>
  <div class="safe" aria-live="polite">
    <p>{heading}</p>
    {#if searchNote && phase !== "search"}<Callout tone="info">{qm(searchNote)}</Callout>{/if}
    {#if cleanupNote && (phase === "ask" || phase === "result")}
      <Callout tone="warn">{t("diagnostics.safe_launch_dialog.cleanup_failed", { note: cleanupNote })}</Callout>
    {/if}

    {#if phase === "intro"}
      {#if suspect === undefined}
        <div aria-busy="true" aria-label={t("diagnostics.safe_launch_dialog.reading_the_crash_report")}><Skeleton lines={3} /></div>
      {:else if suspect === null}
        <p>{nothingNamed} {t("diagnostics.safe_launch_dialog.search_hint")}</p>
        {#if previewError}<p class="error" role="alert">{previewError}</p>{/if}
        {#if launchError}<p class="error" role="alert">{launchError}</p>{/if}
      {:else}
        <p>{t("diagnostics.safe_launch_dialog.report_names", { name: qm(suspect.label) })}</p>
        <ol class="steps" aria-label={t("diagnostics.safe_launch_dialog.test_steps")}>
          {#each testSteps(suspect) as step (step)}<li>{step}</li>{/each}
        </ol>
        <Callout tone="info">{SAVE_NOTE}</Callout>
        <section class="preview" aria-label={t("diagnostics.safe_launch_dialog.what_the_test_runs")}>
          {#if previewError}
            <p class="error" role="alert">{t("diagnostics.safe_launch_dialog.check_failed", { error: previewError })}</p>
            <div class="row"><Button onclick={retryPreview}>{t("diagnostics.safe_launch_dialog.check_again")}</Button></div>
          {:else if !preview}
            <div aria-busy="true" aria-label={t("diagnostics.safe_launch_dialog.checking_the_test")}><Skeleton lines={2} /></div>
          {:else}
            <ImpactNotes impact={preview.impact} {modNames} {name} />
          {/if}
        </section>
        {#if launchError}<p class="error" role="alert">{launchError}</p>{/if}
        {#if game.isBusy}<p class="qm-muted">{t("diagnostics.safe_launch_dialog.close_the_game_to_start")}</p>{/if}
      {/if}
    {:else if phase === "running"}
      <p>{t("diagnostics.safe_launch_dialog.running", { name: suspect?.label })}</p>
      <p class="qm-muted">{t("diagnostics.safe_launch_dialog.this_window_stays_open_and")}</p>
    {:else if phase === "ask"}
      <p>{t("diagnostics.safe_launch_dialog.quartermaster_could_not_tell_how")}</p>
      <p id="safe-ask">{t("diagnostics.safe_launch_dialog.did_the_problem_happen")}</p>
      <div class="row" role="group" aria-labelledby="safe-ask">
        <Button onclick={() => answer("crashed")}>{t("common.yes")}</Button>
        <Button onclick={() => answer("fine")}>{t("common.no")}</Button>
        <Button variant="ghost" onclick={() => answer("stopped")}>{t("diagnostics.safe_launch_dialog.stop")}</Button>
      </div>
    {:else if phase === "result" && suspect}
      <section class="result" aria-label={t("diagnostics.safe_launch_dialog.test_result")}>
        {#if verdict === "fine"}
          <p class="verdict">{t("diagnostics.safe_launch_dialog.cause_found", { name: capitalize(qm(suspect.label)) })}</p>
          {@render fixPath(suspect, preview)}
        {:else if verdict === "crashed"}
          <p class="verdict">{t("diagnostics.safe_launch_dialog.not_the_cause", { name: qm(suspect.label) })}</p>
          <p>{t("diagnostics.safe_launch_dialog.search_the_recent_changes_next")}</p>
          {#if launchError}<p class="error" role="alert">{launchError}</p>{/if}
        {:else if verdict === "failed"}
          <p class="verdict">{t("diagnostics.safe_launch_dialog.did_not_run", { reason: qm(failReason) })}</p>
        {:else}
          <p class="verdict">{t("diagnostics.safe_launch_dialog.stopped_nothing_in_your_profile")}</p>
        {/if}
        {@render restoreOffer(t("diagnostics.safe_launch_dialog.restore_test"))}
      </section>
    {:else if phase === "search" && search}
      <section class="result" aria-label={t("diagnostics.safe_launch_dialog.search_for_the_cause")}>
        {#if search.end === null}
          <p>{searchSources(search)}</p>
          {#if search.trials.length === 0 && !search.running}
            <ol class="steps" aria-label={t("diagnostics.safe_launch_dialog.search_steps")}>
              {#each searchSteps() as step (step)}<li>{step}</li>{/each}
            </ol>
            <Callout tone="info">{SAVE_NOTE}</Callout>
          {/if}
          <div>
            <p id="safe-left">{t("diagnostics.safe_launch_dialog.suspects_left", { count: shownSuspects.length })}</p>
            <ul class="suspects" aria-labelledby="safe-left">
              {#each shownSuspects.slice(0, SHOWN_SUSPECTS) as label, i (i)}<li>{label}</li>{/each}
              {#if shownSuspects.length > SHOWN_SUSPECTS}<li class="qm-muted">{t("common.and_more", { count: shownSuspects.length - SHOWN_SUSPECTS })}</li>{/if}
            </ul>
          </div>
          {#if search.running}
            <p>{t("diagnostics.safe_launch_dialog.search_running", { test: capitalize(testCount(search)), name: qm(search.next?.label) })}</p>
          {:else if search.ask}
            <p>{t("diagnostics.safe_launch_dialog.quartermaster_could_not_tell_how")}</p>
            <p id="search-ask">{t("diagnostics.safe_launch_dialog.did_the_problem_happen")}</p>
            <div class="row" role="group" aria-labelledby="search-ask">
              <Button disabled={searchBusy} onclick={() => answerSearch("crashed")}>{t("common.yes")}</Button>
              <Button disabled={searchBusy} onclick={() => answerSearch("fine")}>{t("common.no")}</Button>
              <Button disabled={searchBusy} onclick={() => answerSearch("unknown")}>{t("diagnostics.safe_launch_dialog.not_sure")}</Button>
              <Button variant="ghost" disabled={searchBusy} onclick={stopSearch}>{t("diagnostics.safe_launch_dialog.stop")}</Button>
            </div>
          {:else}
            {#if search.next}<p>{t("diagnostics.safe_launch_dialog.leaves_out", { test: capitalize(testCount(search)), name: qm(search.next.label) })}</p>{/if}
            {#if search.skipped > 0}
              <p class="qm-muted">{t("diagnostics.safe_launch_dialog.skipped", { count: search.skipped })}</p>
            {/if}
            <section class="preview" aria-label={t("diagnostics.safe_launch_dialog.what_the_test_runs")}>
              {#if searchError}
                <p class="error" role="alert">{searchError}</p>
                <div class="row"><Button disabled={searchBusy} onclick={checkNext}>{t("diagnostics.safe_launch_dialog.check_again")}</Button></div>
              {:else if !searchPreview}
                <div aria-busy="true" aria-label={t("diagnostics.safe_launch_dialog.checking_the_test")}><Skeleton lines={2} /></div>
              {:else}
                <ImpactNotes impact={searchPreview.impact} {modNames} {name} />
              {/if}
            </section>
            {#if game.isBusy}<p class="qm-muted">{t("diagnostics.safe_launch_dialog.close_the_game_to_start")}</p>{/if}
          {/if}
        {:else if found}
          <p class="verdict">{t("diagnostics.safe_launch_dialog.cause_found", { name: capitalize(qm(found.suspect.label)) })}</p>
          {#if searchError}
            <p class="error" role="alert">{searchError}</p>
            {#if !culpritPreview}<div class="row"><Button onclick={previewCulprit}>{t("diagnostics.safe_launch_dialog.check_again")}</Button></div>{/if}
          {/if}
          {@render fixPath(found.suspect, culpritPreview)}
          {@render restoreOffer(t("diagnostics.safe_launch_dialog.restore_tests"))}
        {:else}
          <p class="verdict">{searchEndText(search)}</p>
          {#if searchModsNext(search)}<p>{modsNextNote()}</p>{/if}
          {#if launchError}<p class="error" role="alert">{launchError}</p>{/if}
          {@render restoreOffer(t("diagnostics.safe_launch_dialog.restore_tests"))}
        {/if}
      </section>
    {/if}
  </div>
  {#snippet footer()}
    {#if phase === "intro" && suspect}
      <Button onclick={() => (open = false)}>{t("common.cancel")}</Button>
      <Button disabled={!canSearch} onclick={startSearch}>{t("diagnostics.safe_launch_dialog.search_recent_changes")}</Button>
      <Button variant="primary" disabled={!canLaunch} aria-busy={launching} onclick={launch}>{t("diagnostics.safe_launch_dialog.test_without", { name: qm(suspect.label) })}</Button>
    {:else if phase === "intro" && suspect === null}
      <Button onclick={() => (open = false)}>{t("common.cancel")}</Button>
      <Button variant="primary" disabled={!canSearch} aria-busy={searchBusy} onclick={startSearch}>{t("diagnostics.safe_launch_dialog.search_recent_changes")}</Button>
    {:else if phase === "result" && verdict === "crashed"}
      <Button onclick={() => (open = false)}>{t("common.close")}</Button>
      <Button variant="primary" disabled={!canSearch} aria-busy={searchBusy} onclick={startSearch}>{t("diagnostics.safe_launch_dialog.search_recent_changes")}</Button>
    {:else if phase === "search" && search && search.end === null && !search.running && !search.ask}
      <Button disabled={searchBusy || launching} onclick={stopSearch}>{t("diagnostics.safe_launch_dialog.stop")}</Button>
      <Button variant="primary" disabled={!canLaunchSearch} aria-busy={launching} onclick={launchSearchTest}>{t("diagnostics.safe_launch_dialog.launch_test", { test: testCount(search) })}</Button>
    {:else if phase === "search" && search && searchModsNext(search)}
      <Button onclick={() => (open = false)}>{t("common.close")}</Button>
      <Button variant="primary" disabled={!canSearch} aria-busy={searchBusy} onclick={startSearch}>{t("diagnostics.safe_launch_dialog.search_the_mods")}</Button>
    {:else if phase === "running"}
      <Button disabled>{t("common.close")}</Button>
    {:else}
      <Button onclick={() => (open = false)}>{t("common.close")}</Button>
    {/if}
  {/snippet}
</Dialog>

<style>
  .safe {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }

  p,
  ol,
  ul {
    margin: 0;
  }

  .steps {
    padding-left: var(--qm-space-5);
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
  }

  .suspects,
  .list {
    padding-left: var(--qm-space-5);
  }

  .preview,
  .result {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
  }

  .verdict {
    font-weight: 600;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-2);
  }

  .error {
    color: var(--qm-danger);
  }
</style>
