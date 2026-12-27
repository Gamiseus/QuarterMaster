<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { tick, untrack } from "svelte";
  import { Screen } from "../../components/ui";
  import AboutCard from "./AboutCard.svelte";
  import AppearanceCard from "./AppearanceCard.svelte";
  import BackupsCard from "./BackupsCard.svelte";
  import FoldersCard from "./FoldersCard.svelte";
  import GameWindowCard from "./GameWindowCard.svelte";
  import LaunchCard from "./LaunchCard.svelte";
  import PathsCard from "./PathsCard.svelte";
  import { settingsView } from "./parts.svelte";
  import UpdatesCard from "./UpdatesCard.svelte";

  let page = $state<HTMLElement | null>(null);

  // A part asked for from elsewhere (the search box): bring it into view and to the keyboard.
  $effect(() => {
    const show = settingsView.show;
    if (!show || !page) return;
    untrack(() => (settingsView.show = null));
    void tick().then(() => {
      const part = page?.querySelector<HTMLElement>(`[data-part="${show.part}"]`);
      const name = [...(part?.querySelectorAll<HTMLElement>("[data-setting]") ?? [])].find((n) => n.dataset.setting === show.row);
      const control = name?.querySelector<HTMLElement>("button:not(:disabled), input:not(:disabled)");
      (name ?? part)?.scrollIntoView?.({ block: name ? "center" : "start" });
      (control ?? part)?.focus({ preventScroll: true });
      name?.animate?.([{ background: "var(--qm-raised)" }, { background: "transparent" }], { duration: 1600, easing: "ease-in" });
    });
  });
</script>

<!-- Every part on one page, in as many columns as the window has room for. -->
<Screen title={t("common.settings")}>
  <div class="settings" bind:this={page}>
    <PathsCard />
    <LaunchCard />
    <GameWindowCard />
    <UpdatesCard />
    <BackupsCard />
    <FoldersCard />
    <AppearanceCard />
    <AboutCard />
  </div>
</Screen>

<style>
  .settings {
    columns: 32em;
    column-gap: var(--qm-space-4);
  }

  .settings :global(.settings-card) {
    margin-bottom: var(--qm-space-4);
    break-inside: avoid;
    scroll-margin-top: var(--qm-space-2);
  }

  .settings :global(.settings-card:focus) {
    outline: none;
  }

  .settings :global(.settings-card:focus) {
    border-color: var(--qm-text);
  }

  .settings :global(.control-select) {
    width: min(22em, 100%);
  }

  .settings :global(.number) {
    width: 10ch;
  }
</style>
