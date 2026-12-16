<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  import { call } from "../lib/api";
  import { commands, type ModsSource } from "../lib/bindings";
  import { app } from "../lib/stores/app.svelte";
  import { game } from "../lib/stores/game.svelte";
  import { installs } from "../lib/stores/installs.svelte";
  import { ConfirmDialog } from "./ui";

  // Shown only once a workspace mods folder is set: mod makers switch between the mods they play with
  // and the mods they are making. Each side has its own mods and profiles.
  const shown = $derived(Boolean(app.settings?.workspace_mods_dir));
  const current = $derived<ModsSource>(app.settings?.workspace_mode ? "workspace" : "library");
  const blocked = $derived(
    !app.startupDone ? t("components.mods_source_switch.after_startup") : game.isBusy ? t("components.mods_source_switch.close_game") : installs.blockReason(),
  );
  let target = $state<ModsSource>("workspace");
  let open = $state(false);

  function ask(to: ModsSource) {
    if (to === current || blocked !== null) return;
    target = to;
    open = true;
  }

  async function go() {
    // The launcher starts again on the other set, so nothing more happens here.
    await call(commands.modsSourceSet(target));
    await app.load();
  }
</script>

{#if shown}
  <div class="source" role="group" aria-label={t("components.mods_source_switch.mods_in_use")} data-testid="mods-source">
    {#each [{ value: "library", label: t("components.mods_source_switch.library") }, { value: "workspace", label: t("components.mods_source_switch.workspace") }] as const as s (s.value)}
      <button
        type="button"
        class={{ on: current === s.value }}
        aria-pressed={current === s.value}
        disabled={blocked !== null && current !== s.value}
        title={current === s.value
          ? s.value === "library"
            ? t("components.mods_source_switch.using_library")
            : t("components.mods_source_switch.using_workspace")
          : (blocked ?? (s.value === "library" ? t("components.mods_source_switch.to_library") : t("components.mods_source_switch.to_workspace")))}
        onclick={() => ask(s.value)}
      >
        {s.label}
      </button>
    {/each}
  </div>
{/if}

<ConfirmDialog
  bind:open
  title={target === "workspace" ? t("components.mods_source_switch.ask_workspace") : t("components.mods_source_switch.ask_library")}
  body={target === "workspace" ? t("components.mods_source_switch.ask_workspace_text") : t("components.mods_source_switch.ask_library_text")}
  confirmLabel={t("components.mods_source_switch.switch_and_restart")}
  danger={false}
  onconfirm={go}
/>

<style>
  .source {
    display: flex;
    flex: none;
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    overflow: hidden;
  }

  button {
    padding: var(--qm-space-1) var(--qm-space-2);
    border: 0;
    background: transparent;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    transition: background var(--qm-dur-fast) var(--qm-ease);
  }

  button:hover:not(:disabled):not(.on) {
    background: var(--qm-raised);
    color: var(--qm-text);
  }

  button.on {
    background: color-mix(in srgb, var(--qm-accent) 18%, transparent);
    color: var(--qm-text);
    font-weight: 600;
  }

  button:disabled {
    opacity: 0.5;
  }

  button:focus-visible {
    outline: none;
    box-shadow: inset var(--qm-focus-ring);
  }
</style>
