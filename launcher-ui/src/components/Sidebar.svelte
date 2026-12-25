<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { tick, type Component } from "svelte";
  import { showEngine } from "../lib/engine/windows";
  import { openConflicts } from "../lib/patches/explain";
  import { app, type Page } from "../lib/stores/app.svelte";
  import { fixes } from "../lib/stores/fixes.svelte";
  import { loadOrder } from "../lib/stores/loadorder.svelte";
  import { sidebar } from "../lib/stores/sidebar.svelte";
  import { toasts } from "../lib/stores/toasts.svelte";
  import ProfileList from "../screens/profiles/ProfileList.svelte";
  import BlockingBanner from "./BlockingBanner.svelte";
  import GameRunningBanner from "./GameRunningBanner.svelte";
  import HealthSummary from "./HealthSummary.svelte";
  import LaunchButton from "./LaunchButton.svelte";
  import OtherModSet from "./OtherModSet.svelte";
  import { IconBrowse, IconDiagnostics, IconEngine, IconMods, IconPatches, IconSaves, IconSettings, IconSidebar, IconWindow } from "./icons";
  import { IconButton } from "./ui";

  const places: { page: Page; label: string; icon: Component }[] = $derived([
    { page: "mods", label: t("mods.mods_screen.mods"), icon: IconMods },
    { page: "browse", label: t("common.browse"), icon: IconBrowse },
    { page: "patches", label: t("mods.detail_panel.patches"), icon: IconPatches },
    { page: "saves", label: t("saves.saves_screen.saves"), icon: IconSaves },
    { page: "diagnostics", label: t("diagnostics.diagnostics_screen.diagnostics"), icon: IconDiagnostics },
    { page: "settings", label: t("common.settings"), icon: IconSettings },
  ]);

  const isAt = (page: Page) => app.page === page;
  const go = (page: Page) => app.goTo(page);
  /** What HealthSummary says in the open pane, for the folded one's Patches button. */
  const news = $derived.by(() => {
    const sim = loadOrder.shown;
    if (sim.status === "error") return [t("components.health_summary.could_not_check_retry")];
    if (sim.status !== "ready") return [];
    const open = openConflicts(sim.data).length;
    const review = fixes.attention.total;
    return [
      ...(open > 0 ? [t("components.health_summary.conflicts", { count: open })] : []),
      ...(review > 0 ? [t("components.health_summary.fixes_to_review", { count: review })] : []),
    ];
  });

  let root = $state<HTMLElement>();
  /** The button that folds is another one than the button that unfolds: the keyboard goes along. */
  async function fold() {
    sidebar.toggle();
    await tick();
    root?.querySelector<HTMLElement>("[data-fold]")?.focus();
  }
  const openEngine = () => void showEngine().catch(() => {});
</script>

{#if sidebar.folded}
  <div class="strip" bind:this={root}>
    <LaunchButton small />
    <ProfileList small />
    <nav aria-label={t("components.sidebar.main")}>
      {#each places as p (p.page)}
        {@const say = p.page === "patches" ? news : []}
        <IconButton icon={p.icon} label={[p.label, ...say].join(", ")} class={["place-icon", { at: isAt(p.page), news: say.length > 0 }]} aria-current={isAt(p.page) ? "page" : undefined} onclick={() => go(p.page)} />
      {/each}
      <IconButton icon={IconEngine} label={t("components.sidebar.mod_engine")} class="place-icon" onclick={openEngine} />
    </nav>
    <IconButton class="fold" icon={IconSidebar} label={t("components.sidebar.expand")} aria-expanded={false} data-fold onclick={fold} />
  </div>
{:else}
  <div class="pane" bind:this={root}>
    <div class="launch"><LaunchButton /></div>
    <div class="says">
      <GameRunningBanner />
      <BlockingBanner />
      <HealthSummary />
    </div>
    <div class="lists">
      <ProfileList />
      <OtherModSet />
    </div>
    <nav aria-label={t("components.sidebar.main")}>
      {#each places as p (p.page)}
        <button type="button" class="place" aria-current={isAt(p.page) ? "page" : undefined} onclick={() => go(p.page)}>{p.label}</button>
      {/each}
      <div class="foot">
        <!-- The notices lie over this room, above any dialog (Toasts). -->
        <div style:height="{toasts.height}px"></div>
        <div class="engine">
          <button type="button" class="place" title={t("modengine.mod_engine_screen.intro")} onclick={openEngine}>{t("components.sidebar.mod_engine")}<IconWindow /></button>
          <IconButton icon={IconSidebar} label={t("components.sidebar.collapse")} aria-expanded={true} data-fold class="fold" onclick={fold} />
        </div>
      </div>
    </nav>
  </div>
{/if}

<style>
  .pane,
  .strip {
    display: flex;
    flex: none;
    flex-direction: column;
    min-height: 0;
    border-right: 1px solid var(--qm-border);
    background: var(--qm-popover);
    font-size: var(--qm-text-13);
  }

  .pane {
    width: var(--qm-sidebar-w-open);
    overflow: hidden auto;
  }

  .strip {
    align-items: center;
    gap: var(--qm-space-2);
    width: var(--qm-sidebar-w);
    padding: var(--qm-space-2) 0;
  }

  .strip nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin-top: var(--qm-space-2);
  }

  .strip :global(.at) {
    background: var(--qm-raised);
    color: var(--qm-text);
  }

  .strip :global(.news) {
    position: relative;
  }

  .strip :global(.news)::after {
    position: absolute;
    top: 3px;
    right: 3px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--qm-warn);
    content: "";
  }

  .strip > :global(.fold) {
    margin-top: auto;
  }

  /* In a low window the rest scrolls under it. */
  .launch {
    position: sticky;
    top: 0;
    z-index: 1;
    flex: none;
    padding: var(--qm-space-3) var(--qm-space-3) var(--qm-space-2);
    background: var(--qm-popover);
  }

  .says {
    flex: none;
    padding: 0 var(--qm-space-4) var(--qm-space-3);
  }

  /* With many profiles only this part scrolls. */
  .lists {
    flex: 0 1 auto;
    min-height: calc(var(--qm-row-h) * 3);
    border-block: 1px solid var(--qm-border);
    overflow-y: auto;
  }

  .pane nav {
    display: flex;
    flex: 1 0 auto;
    flex-direction: column;
  }

  .place {
    display: flex;
    flex: none;
    align-items: center;
    width: 100%;
    min-height: calc(var(--qm-row-h) + 2px);
    padding: 0 var(--qm-space-4);
    border: 0;
    background: none;
    font-size: var(--qm-text-14);
    text-align: left;
  }

  .place:hover {
    background: var(--qm-hover);
  }

  .place[aria-current] {
    background: var(--qm-raised);
    font-weight: 600;
  }

  .place:focus-visible {
    box-shadow: inset 0 0 0 2px var(--qm-text);
  }

  /* In a low window the places scroll under it, so a notice never hides one for good. */
  .foot {
    position: sticky;
    bottom: 0;
    margin-top: auto;
    background: var(--qm-popover);
    padding-top: var(--qm-space-3);
  }

  .engine {
    display: flex;
    align-items: center;
    box-shadow: inset 0 1px var(--qm-border);
  }

  .engine .place {
    flex: 1;
    width: auto;
    min-width: 0;
    min-height: calc(var(--qm-row-h) + 8px);
  }

  .engine .place :global(.qm-icon) {
    margin-left: var(--qm-space-2);
    color: var(--qm-text-muted);
  }

  .engine > :global(.fold) {
    margin-right: var(--qm-space-2);
    background: none;
  }
</style>
