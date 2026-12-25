<script lang="ts">
  import { untrack } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import { call } from "../lib/api";
  import { commands, type ModsSource } from "../lib/bindings";
  import { app } from "../lib/stores/app.svelte";
  import { game } from "../lib/stores/game.svelte";
  import { installs } from "../lib/stores/installs.svelte";
  import { profiles } from "../lib/stores/profiles.svelte";
  import { sidebar } from "../lib/stores/sidebar.svelte";
  import { IconChevronDown, IconChevronRight } from "./icons";
  import { Button, ConfirmDialog } from "./ui";

  // Shown only once a workspace mods folder is set: mod makers switch between the mods they play with
  // and the mods they are making. Each side has its own mods and profiles.
  const folder = $derived(app.settings?.workspace_mods_dir ?? null);
  const current = $derived<ModsSource>(app.settings?.workspace_mode ? "workspace" : "library");
  const target = $derived<ModsSource>(current === "workspace" ? "library" : "workspace");
  const blocked = $derived(
    !app.startupDone ? t("components.mods_source_switch.after_startup") : game.isBusy ? t("components.mods_source_switch.close_game") : installs.blockReason(),
  );
  const about = $derived(target === "library" ? t("components.mods_source_switch.to_library") : t("components.mods_source_switch.to_workspace"));
  let asking = $state(false);
  let picked = $state<string | null>(null);

  $effect(() => {
    void [folder, current];
    if (folder) untrack(() => profiles.loadOther().catch(() => {}));
  });

  function ask(profile: string | null) {
    picked = profile;
    asking = true;
  }

  async function go() {
    // The launcher starts again on the other set, so nothing more happens here.
    await call(commands.modsSourceSet(target, picked));
    await app.load();
  }
</script>

{#if folder}
  <button type="button" class="fold" aria-expanded={sidebar.otherOpen} title={about} data-testid="mods-source" onclick={() => (sidebar.otherOpen = !sidebar.otherOpen)}>
    <span>{target === "library" ? t("components.mods_source_switch.library") : t("components.mods_source_switch.workspace")}</span>
    {#if sidebar.otherOpen}<IconChevronDown />{:else}<IconChevronRight />{/if}
  </button>
  {#if sidebar.otherOpen}
    <ul>
      {#each profiles.other.filter((p) => !p.is_builtin) as p (p.id)}
        <li><button type="button" class="other" disabled={blocked !== null} title={blocked ?? about} onclick={() => ask(p.id)}>{p.name}</button></li>
      {:else}
        <li class="none"><Button size="sm" disabled={blocked !== null} title={blocked ?? about} onclick={() => ask(null)}>{t("components.mods_source_switch.switch_and_restart")}</Button></li>
      {/each}
    </ul>
    <p>{blocked ?? about}</p>
  {/if}
{/if}

<ConfirmDialog
  bind:open={asking}
  title={target === "workspace" ? t("components.mods_source_switch.ask_workspace") : t("components.mods_source_switch.ask_library")}
  body={target === "workspace" ? t("components.mods_source_switch.ask_workspace_text") : t("components.mods_source_switch.ask_library_text")}
  confirmLabel={t("components.mods_source_switch.switch_and_restart")}
  danger={false}
  onconfirm={go}
/>

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .fold,
  .other {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
    min-height: var(--qm-row-h);
    padding: 0 var(--qm-space-4);
    border: 0;
    background: none;
    text-align: left;
  }

  .fold > :global(.qm-icon) {
    color: var(--qm-text-muted);
  }

  .other,
  .none {
    padding-left: var(--qm-space-6);
  }

  .fold:hover,
  .other:hover:not(:disabled) {
    background: var(--qm-hover);
  }

  :is(.fold, .other):focus-visible {
    box-shadow: inset 0 0 0 2px var(--qm-text);
  }

  .other:disabled {
    opacity: 0.5;
  }

  p {
    margin: 0;
    padding: 2px var(--qm-space-4) var(--qm-space-1) var(--qm-space-6);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }
</style>
