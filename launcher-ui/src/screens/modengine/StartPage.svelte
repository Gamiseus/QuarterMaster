<script lang="ts">
  // No mod is open: the workspace's mods, the installed ones to read, and a new one.
  import { t } from "../../lib/i18n.svelte";
  import { Button, Callout, EmptyState, Skeleton } from "../../components/ui";
  import { showLauncher } from "../../lib/engine/windows";
  import { app } from "../../lib/stores/app.svelte";
  import { engine, type EngineTarget } from "../../lib/stores/engine.svelte";
  import ProjectList from "./ProjectList.svelte";

  let { onselect }: { onselect: (target: EngineTarget) => void } = $props();
</script>

<div class="page">
  {#if app.info?.game.status === "ready" && !app.info.game.data}
    <Callout tone="warn" title={t("modengine.start.no_game")}>
      {t("modengine.start.no_game_text")}
      {#snippet action()}<Button size="sm" onclick={() => void showLauncher("settings").catch(() => {})}>{t("modengine.mod_engine_screen.open_settings")}</Button>{/snippet}
    </Callout>
  {/if}
  {#if engine.projects === null}
    <Skeleton lines={6} />
  {:else if !engine.projects.workspace_set}
    <EmptyState title={t("modengine.mod_engine_screen.set_a_workspace_mods_folder")} body={t("modengine.mod_engine_screen.no_workspace_text")}>
      {#snippet action()}
        <Button variant="primary" onclick={() => void showLauncher("settings").catch(() => {})}>{t("modengine.mod_engine_screen.open_settings")}</Button>
      {/snippet}
    </EmptyState>
  {:else}
    {#if engine.projects.projects.length === 0}<p>{t("modengine.mod_engine_screen.pick_text")}</p>{/if}
    <ProjectList {onselect} />
  {/if}
</div>

<style>
  .page {
    display: grid;
    container-type: inline-size;
    gap: var(--qm-space-3);
    padding: var(--qm-space-4);
  }

  p {
    max-width: var(--qm-measure);
    margin: 0;
    color: var(--qm-text-muted);
  }
</style>
