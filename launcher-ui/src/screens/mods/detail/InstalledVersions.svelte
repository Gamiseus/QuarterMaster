<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Button, ConfirmDialog, Section } from "../../../components/ui";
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

<Section title={t("mods.installed_versions.installed_versions")} description={t("mods.installed_versions.pick_the_version_a_profile")} flush data-testid="installed-versions">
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
</Section>

<ConfirmDialog
  bind:open={confirmOpen}
  title={t("mods.installed_versions.confirm_title", { version: target })}
  body={t("mods.installed_versions.confirm_body", { version: target, name: summary.name })}
  confirmLabel={t("mods.installed_versions.remove_version")}
  onconfirm={remove}
/>

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: var(--qm-space-3);
    min-height: calc(var(--qm-row-h) + 6px);
    padding: 3px var(--qm-space-3);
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
</style>
