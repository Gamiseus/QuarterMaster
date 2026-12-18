<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Button, ConfirmDialog } from "../../../components/ui";
  import { call } from "../../../lib/api";
  import { commands, type ModSummary } from "../../../lib/bindings";
  import { installs } from "../../../lib/stores/installs.svelte";
  import { mods as modsStore } from "../../../lib/stores/mods.svelte";
  import { toasts } from "../../../lib/stores/toasts.svelte";

  interface Props {
    summary: ModSummary;
  }

  let { summary }: Props = $props();

  let confirmOpen = $state(false);
  let target = $state("");
  const blocked = $derived(installs.blockReason("uninstall"));

  function ask(version: string) {
    target = version;
    confirmOpen = true;
  }

  async function remove() {
    const version = target;
    await call(commands.modVersionRemove(summary.id, version));
    toasts.info(t("mods.installed_versions.removed", { version, name: summary.name }));
    await modsStore.load();
  }
</script>

<div class="versions" data-testid="installed-versions">
  <span class="label">{t("mods.installed_versions.installed_versions")}</span>
  <ul aria-label={t("mods.installed_versions.of", { name: summary.name })}>
    {#each summary.installed_versions as v (v)}
      <li>
        <span class="version">{v}</span>
        {#if v === summary.version}
          <span class="qm-muted note">{t("mods.installed_versions.used_by_this_profile")}</span>
        {/if}
        <Button size="sm" variant="ghost" disabled={blocked !== null} title={blocked ?? undefined} aria-label={t("mods.installed_versions.remove_label", { version: v })} onclick={() => ask(v)}>
          {t("common.remove")}
        </Button>
      </li>
    {/each}
  </ul>
  <span class="qm-muted help">{t("mods.installed_versions.pick_the_version_a_profile")}</span>
</div>

<ConfirmDialog
  bind:open={confirmOpen}
  title={t("mods.installed_versions.confirm_title", { version: target })}
  body={t("mods.installed_versions.confirm_body", { version: target, name: summary.name })}
  confirmLabel={t("mods.installed_versions.remove_version")}
  onconfirm={remove}
/>

<style>
  .versions {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
  }

  .label {
    font-size: var(--qm-text-12);
    color: var(--qm-text-muted);
  }

  ul {
    margin: 0;
    padding: 0;
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: var(--qm-space-3);
    min-height: 32px;
    padding: 0 var(--qm-space-1) 0 var(--qm-space-2);
  }

  li + li {
    border-top: 1px solid var(--qm-border);
  }

  .version {
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
  }

  .note {
    flex: 1;
    font-size: var(--qm-text-12);
  }

  li :global(button) {
    margin-left: auto;
  }

  .help {
    font-size: var(--qm-text-12);
  }
</style>
