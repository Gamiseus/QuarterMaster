<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { Button, Screen } from "../../components/ui";
  import { diagnostics } from "../../lib/stores/diagnostics.svelte";
  import { jobs } from "../../lib/stores/jobs.svelte";
  import { setup } from "../../lib/stores/setup.svelte";
  import CrashList from "./CrashList.svelte";
  import HealthCard from "./HealthCard.svelte";
  import LogConsole from "./LogConsole.svelte";
  import TraceDialog from "./TraceDialog.svelte";

  let building = $state(false);
  let traceOpen = $state(false);
  const bundleRunning = $derived(building || jobs.list.some((j) => j.kind === "diagnostic_bundle"));

  // Fresh health and crashes each time the screen opens; events keep them current afterwards.
  $effect(() => untrack(() => diagnostics.load()));

  async function bugReport() {
    building = true;
    try {
      await diagnostics.buildBundle();
    } catch {
      // jobs.track or call() already reported it.
    } finally {
      building = false;
    }
  }
</script>

<Screen
  title={t("diagnostics.diagnostics_screen.diagnostics")}
  intro={t("diagnostics.diagnostics_screen.intro")}
  scroll={false}
>
  {#snippet actions()}
    <Button title={t("diagnostics.diagnostics_screen.for_mod_makers_starts_the")} onclick={() => (traceOpen = true)}>{t("diagnostics.diagnostics_screen.trace_globals")}</Button>
    <Button
      disabled={bundleRunning}
      title={t("diagnostics.diagnostics_screen.saves_a_zip_of_your")}
      onclick={bugReport}>{t("diagnostics.diagnostics_screen.bug_report")}</Button
    >
    <Button
      variant="primary"
      title={t("diagnostics.diagnostics_screen.opens_a_new_issue_on")}
      onclick={() => (setup.reportOpen = true)}>{t("settings.about_card.report")}</Button
    >
  {/snippet}
  <div class="diag">
    <div class="top">
      <HealthCard />
      <CrashList />
    </div>
    <LogConsole />
  </div>
</Screen>
<TraceDialog bind:open={traceOpen} />

<style>
  .diag {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
    overflow-y: auto;
    container-type: size;
  }

  /* The crashes, and the checks beside them. They give way before the log does: each scrolls. */
  .top {
    display: grid;
    flex: 0 1 auto;
    grid-template-rows: minmax(0, auto);
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    max-height: 62%;
    min-height: 0;
  }

  .top > :global(:first-child) {
    border-right: 1px solid var(--qm-border);
  }

  .diag :global(.console) {
    flex: 1 0 13em;
    min-height: 0;
    border-top: 1px solid var(--qm-border);
  }

  /* No room beside each other (large text): under one another. */
  @container (max-width: 44em) {
    .top {
      grid-template-rows: auto auto;
      grid-template-columns: minmax(0, 1fr);
    }

    .top > :global(:first-child) {
      border-right: 0;
    }
  }

  /* Too little room for each to scroll by itself: all of it on one page that scrolls. */
  @container (max-width: 44em) or (max-height: 28em) {
    .top {
      flex: none;
      max-height: none;
    }

    .diag :global(.console) {
      flex: 1 0 20em;
    }

    .top > :global(*) {
      min-height: auto;
    }

    .top :global(.card-scroll) {
      flex: none;
      overflow: visible;
    }
  }
</style>
