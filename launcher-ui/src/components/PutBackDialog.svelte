<script lang="ts">
  import { untrack } from "svelte";
  import { t } from "../lib/i18n.svelte";
  import { app } from "../lib/stores/app.svelte";
  import { game } from "../lib/stores/game.svelte";
  import { prelaunch } from "../lib/stores/prelaunch.svelte";
  import { saves } from "../lib/stores/saves.svelte";
  import { Button, ConfirmDialog, Dialog } from "./ui";

  let busy = $state(false);

  // At the start and each time the game closes: a launch without mods may wait for an answer.
  $effect(() => {
    if (app.startupDone && !game.isBusy) untrack(() => void saves.checkPutBack().catch(() => {}));
  });

  async function answer(putBack: boolean) {
    busy = true;
    try {
      await saves.answerPutBack(putBack);
    } catch {
      // call() already showed the error; the question stays.
    } finally {
      busy = false;
    }
  }
</script>

<!-- Closed without an answer, it asks again after the next start. -->
<Dialog
  bind:open={() => saves.putBack !== null && !game.isBusy, (v) => { if (!v) saves.putBack = null; }}
  title={t("components.put_back_dialog.title")}
  description={t("components.put_back_dialog.text", { slot: saves.putBack ? saves.nameFor(saves.putBack.slot_id) : "" })}
  initialFocus="content"
  dismissible={!busy}
>
  {#snippet footer()}
    <Button disabled={busy} onclick={() => answer(false)}>{t("components.put_back_dialog.keep")}</Button>
    <Button variant="primary" disabled={busy} onclick={() => answer(true)}>{t("components.put_back_dialog.put_back")}</Button>
  {/snippet}
</Dialog>

<ConfirmDialog
  bind:open={() => prelaunch.backupFailed !== null, (v) => { if (!v) prelaunch.backupFailed = null; }}
  title={t("components.put_back_dialog.no_backup_title")}
  body={t("components.put_back_dialog.no_backup_text")}
  confirmLabel={t("components.put_back_dialog.no_backup_launch")}
  onconfirm={() => prelaunch.launchWithoutBackup()}
>
  {#if prelaunch.backupFailed?.why}<p class="qm-muted">{prelaunch.backupFailed.why}</p>{/if}
</ConfirmDialog>
