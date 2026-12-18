<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { Button, Dialog, KeyValueList } from "../../components/ui";
  import { setup } from "../../lib/stores/setup.svelte";

  let busy = $state(false);
  const found = $derived(setup.legacy);
  const rows = $derived(
    found
      ? [
          { label: t("setup.legacy_data_dialog.found_in"), value: found.path, mono: true },
          { label: t("common.mods"), value: String(found.mods) },
          { label: t("common.profiles"), value: String(found.profiles) },
        ]
      : [],
  );

  async function move() {
    busy = true;
    try {
      await setup.moveLegacy();
    } catch {
      // call() reported it; the dialog stays to try again or start fresh.
    } finally {
      busy = false;
    }
  }
</script>

<Dialog
  bind:open={() => found !== null, (v) => !v && !busy && setup.declineLegacy()}
  title={t("setup.legacy_data_dialog.bring_your_earlier_setup_along")}
  description={t("setup.legacy_data_dialog.an_earlier_quartermaster_kept_its")}
  dismissible={!busy}
  explicitClose
>
  <KeyValueList label={t("setup.legacy_data_dialog.earlier_quartermaster_data")} items={rows} />
  <p class="qm-muted note">
    {t("setup.legacy_data_dialog.moving_takes_the_whole_folder")}
  </p>
  {#snippet footer()}
    <Button disabled={busy} onclick={() => setup.declineLegacy()}>{t("setup.legacy_data_dialog.start_fresh")}</Button>
    <Button variant="primary" disabled={busy} onclick={move}>{busy ? t("setup.legacy_data_dialog.moving") : t("setup.legacy_data_dialog.move")}</Button>
  {/snippet}
</Dialog>

<style>
  .note {
    margin: var(--qm-space-3) 0 0;
    font-size: var(--qm-text-13);
  }
</style>
