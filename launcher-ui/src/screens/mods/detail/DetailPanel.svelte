<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import { IconClose, IconMore } from "../../../components/icons";
  import { Button, Checkbox, Badge, EmptyState, IconButton, Menu, ScrollRegion, Skeleton, Heading, Tabs } from "../../../components/ui";
  import { call, errorText } from "../../../lib/api";
  import { modStates, type ModStatus } from "../../../lib/modlist/status";
  import { showEngine } from "../../../lib/engine/windows";
  import { commands, type ConfigValue, type ModDetail, type ModSummary } from "../../../lib/bindings";
  import { onEvent } from "../../../lib/events";
  import { stableJson } from "../../../lib/json";
  import { installs } from "../../../lib/stores/installs.svelte";
  import { optionDrafts } from "../../../lib/stores/optiondrafts.svelte";
  import { patches } from "../../../lib/stores/patches.svelte";
  import { modsView } from "../mods-view.svelte";
  import LoadOrderTab from "./LoadOrderTab.svelte";
  import OptionsTab from "./OptionsTab.svelte";
  import OverviewTab from "./OverviewTab.svelte";
  import PatchesTab from "./PatchesTab.svelte";
  import AssetFiles from "./AssetFiles.svelte";
  import ModFiles from "./ModFiles.svelte";
  import SecurityTab from "./SecurityTab.svelte";
  import UninstallDialog from "./UninstallDialog.svelte";
  import UpdateAction from "./UpdateAction.svelte";

  interface Props {
    /** The focused mod, with the list's current enabled flag. */
    mod: ModSummary | null;
    status?: ModStatus;
    canMutate: boolean;
    /** Why the active profile cannot be changed now; null when it can. */
    blocked: string | null;
    onenabledchange?: (enabled: boolean) => void;
    /** Shown as a Close button in the header (the narrow-window overlay). */
    onclose?: () => void;
  }

  let { mod, status, canMutate, blocked, onenabledchange, onclose }: Props = $props();

  type DetailState = { status: "loading" } | { status: "ready"; data: ModDetail } | { status: "error"; message: string };

  let detail = $state<DetailState>({ status: "loading" });
  let seq = 0;
  let uninstallOpen = $state(false);
  let uninstallTarget = $state<ModSummary | null>(null);

  const uninstallReason = $derived(installs.blockReason("uninstall") ?? (mod?.is_workspace_linked ? t("mods.mod_list.workspace_mod") : undefined));
  const states = $derived(mod ? modStates(status, mod.enabled) : []);
  const highRisk = $derived(detail.status === "ready" && detail.data.security_report.has_high_risk);
  const actions = $derived([
    ...(mod
      ? [
          { label: t("modengine.mod_engine_screen.open_folder"), onselect: () => void call(commands.modReveal(mod.id)).catch(() => {}) },
          {
            label: mod.is_workspace_linked ? t("mods.overview_tab.edit_engine") : t("mods.overview_tab.open_engine"),
            onselect: () => void showEngine(mod, mod.is_workspace_linked).catch(() => {}),
          },
        ]
      : []),
    {
      separatorBefore: true,
      label: t("mods.common.uninstall_more"),
      danger: true,
      disabled: uninstallReason !== undefined,
      disabledReason: uninstallReason,
      onselect: () => {
        uninstallTarget = mod;
        uninstallOpen = true;
      },
    },
  ]);

  const modId = $derived(mod?.id ?? null);
  const tabs = $derived([
    { value: "overview", label: t("mods.detail_panel.overview") },
    ...(mod?.has_config ? [{ value: "options", label: optionDrafts.has(mod.id) ? t("mods.detail_panel.options_unsaved") : t("mods.detail_panel.options") }] : []),
    { value: "load-order", label: t("mods.detail_panel.load_order") },
    { value: "patches", label: t("mods.detail_panel.patches") },
    { value: "files", label: t("mods.asset_files.files") },
    { value: "security", label: t("mods.detail_panel.security") },
  ]);

  /** `quiet` keeps the current detail on screen until the new one lands (a refresh, not a new mod). */
  async function load(id: string, quiet = false): Promise<void> {
    const mine = ++seq;
    if (!quiet || detail.status !== "ready") detail = { status: "loading" };
    try {
      const data = await call(commands.modDetail(id), { expect: ["not_found"] });
      if (mine !== seq) return;
      if (quiet && detail.status === "ready" && detail.data.summary.id === id) {
        // Update only what changed, so an unchanged config keeps the options form's unsaved edits.
        const prev = detail.data;
        const changed = Object.entries(data).filter(([k, v]) => stableJson(prev[k as keyof ModDetail]) !== stableJson(v));
        Object.assign(prev, Object.fromEntries(changed));
      } else {
        detail = { status: "ready", data };
      }
    } catch (e) {
      if (mine !== seq) return;
      // A failed refresh keeps what is shown; call() reports it, except for a mod that was just uninstalled.
      if (quiet && detail.status === "ready" && detail.data.summary.id === id) return;
      detail = { status: "error", message: errorText(e) };
    }
  }

  $effect(() => {
    const id = modId;
    if (!id) return;
    untrack(() => {
      void load(id);
      patches.load(id).catch(() => {});
    });
    // The mod set changed (enable state, install, update): the open mod's detail may be stale.
    return onEvent((e) => {
      if (e.type === "invalidated" && e.scope === "mods") void load(id, true);
    });
  });

  $effect(() => {
    if (!tabs.some((x) => x.value === modsView.detailTab)) modsView.detailTab = "overview";
  });

  function configSaved(id: string, values: Partial<Record<string, ConfigValue>>) {
    // Another mod can be open by the time a save is done.
    if (detail.status === "ready" && detail.data.summary.id === id) detail = { status: "ready", data: { ...detail.data, saved_config: values } };
  }
</script>

{#if !mod}
  <div class="pick"><EmptyState title={t("mods.detail_panel.select")} body={t("mods.detail_panel.select_text")} /></div>
{:else}
  <div class="detail-panel">
    <header class="head">
      <div class="title">
        <Heading level={2} class="mod-name">{mod.name}</Heading>
        <p class="qm-muted">
          {mod.kind === "assets" ? t("mods.common.assets_only") : t("mods.detail_panel.version", { version: mod.version })}{#if mod.authors.length > 0}, {mod.authors.join(", ")}{/if}
        </p>
      </div>
      <div class="corner">
        <!-- Beside the list its row has this menu. -->
        {#if onclose}
          <Menu items={actions} align="end">
            {#snippet trigger({ props })}
              <IconButton icon={IconMore} label={t("mods.detail_panel.more_actions")} {...props} />
            {/snippet}
          </Menu>
          <IconButton icon={IconClose} label={t("mods.detail_panel.close")} onclick={onclose} />
        {/if}
      </div>
      <div class="controls">
        <!-- Beside the list its row has the tick and the states; over it, this is the only place to see them. -->
        {#if onclose}
          <Checkbox checked={mod.enabled} label={t("mods.detail_panel.enabled")} disabled={blocked !== null} title={blocked ?? undefined} onCheckedChange={(v: boolean) => onenabledchange?.(v)} />
          {#each states as s (s.kind)}
            <button type="button" class="qm-link" title={s.hint} onclick={() => (modsView.detailTab = "patches")}><Badge tone={s.tone}>{s.text}</Badge></button>
          {/each}
        {/if}
        {#if highRisk}
          <button type="button" class="qm-link" title={t("mods.security_tab.high_risk_text")} onclick={() => (modsView.detailTab = "security")}><Badge tone="danger">{t("mods.security_tab.high_risk")}</Badge></button>
        {/if}
        <UpdateAction {mod} />
      </div>
    </header>
    {#if detail.status === "loading"}
      <div class="wait" aria-busy="true" aria-label={t("mods.detail_panel.loading")}>
        <Skeleton lines={6} />
      </div>
    {:else if detail.status === "error"}
      <div class="error" role="alert">
        <p>{qm(detail.message)}</p>
        <Button size="sm" onclick={() => load(mod.id)}>{t("common.retry")}</Button>
      </div>
    {:else}
      {@const data = detail.data}
      <Tabs bind:value={modsView.detailTab} {tabs} class="detail-tabs" fill>
        {#snippet content(value)}
          <!-- The header and tabs stay put; only this body scrolls. -->
          <ScrollRegion class="body" label={tabs.find((x) => x.value === value)?.label}>
            {#if value === "overview"}
              <OverviewTab detail={data} />
            {:else if value === "options" && data.config_schema}
              <OptionsTab
                modId={mod.id}
                schema={data.config_schema}
                saved={data.saved_config}
                {canMutate}
                onsaved={configSaved}
              />
            {:else if value === "options"}
              <p class="qm-muted">{t("mods.detail_panel.no_options")}</p>
            {:else if value === "load-order"}
              <LoadOrderTab modId={mod.id} enabled={mod.enabled} manifest={data.manifest} />
            {:else if value === "patches"}
              <PatchesTab modId={mod.id} {blocked} workspaceMod={mod.is_workspace_linked ? mod : null} />
            {:else if value === "files"}
              <div class="files-tab">
                {#if data.asset_files.length > 0}<AssetFiles files={data.asset_files} modId={mod.id} modName={mod.name} />{/if}
                {#if mod.kind !== "assets" || data.asset_files.length === 0}<ModFiles modId={mod.id} modName={mod.name} version={mod.version} />{/if}
              </div>
            {:else}
              <SecurityTab report={data.security_report} integrity={data.integrity} />
            {/if}
          </ScrollRegion>
        {/snippet}
      </Tabs>
    {/if}
  </div>
{/if}

<UninstallDialog bind:open={uninstallOpen} target={uninstallTarget} />

<style>
  /* Fills the column; the head and the tabs stay and the tab's body scrolls. */
  .detail-panel {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  .pick,
  .wait {
    padding: var(--qm-space-4);
  }

  .head {
    display: grid;
    flex: none;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: start;
    padding: var(--qm-space-3) var(--qm-space-4) var(--qm-space-2);
  }

  .title {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .title :global(.mod-name) {
    font-family: var(--qm-font-display);
    font-size: var(--qm-text-20);
  }

  .title p {
    margin: 0;
    font-size: var(--qm-text-13);
  }

  .corner {
    display: flex;
  }

  .controls {
    display: flex;
    grid-column: 1 / -1;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-1) var(--qm-space-3);
    margin-top: var(--qm-space-1);
  }

  .controls:not(:has(*)) {
    display: none;
  }

  .controls :global(.badge) {
    font-size: var(--qm-text-13);
  }

  .detail-panel :global(.detail-tabs) {
    gap: 0;
  }

  .detail-panel :global(.detail-tabs > .qm-tab-list) {
    padding: 0 var(--qm-space-4);
  }

  .error {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--qm-space-2);
    padding: var(--qm-space-4);
    font-size: var(--qm-text-13);
  }

  .error p {
    margin: 0;
  }

  .files-tab {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }

  /* Each tab lays itself out in as many columns as the page has room for; running text
     (a readme, a note) keeps a readable line length inside its column. */
  .detail-panel :global(.body) {
    container-type: inline-size;
    padding: var(--qm-space-3) var(--qm-space-4) var(--qm-space-5);
    font-size: var(--qm-text-13);
  }
</style>
