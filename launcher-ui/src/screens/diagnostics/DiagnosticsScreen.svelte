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
    gap: var(--qm-space-4);
    min-height: 0;
  }

  /* Health and crashes sit side by side at the same height, each capped at 40% of the screen (half in a tall window). */
  /* The cards give way before the log does: they scroll inside, and the log keeps enough
     height to read (more than 200px of lines at 1280x800). */
  .top {
    flex: 0 1 auto;
    min-height: 0;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    grid-template-rows: minmax(0, auto);
    gap: var(--qm-space-4);
    /* Both cards are as tall as the taller one: no gap under the shorter. */
    align-items: stretch;
  }

  .top :global(:is(.health, .crashes)) {
    display: flex;
    flex-direction: column;
    max-height: 40vh;
    min-height: 0;
  }

  /* A taller window has the room: the log below still keeps more than a third of it. */
  @media (min-height: 780px) {
    .top :global(:is(.health, .crashes)) {
      max-height: 50vh;
    }
  }

  .diag :global(.console) {
    flex: 1 0 21rem;
  }

  /* A short window (700 high): the log keeps six lines or so, so the cards above can show
     more than their first check. */
  @media (max-height: 779px) {
    .diag :global(.console) {
      flex-basis: 15rem;
    }
  }

  .top :global(.card-scroll) {
    flex: 0 1 auto;
    min-height: 0;
  }
</style>
