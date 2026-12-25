<script lang="ts">
  import { onFileDrop } from "../../../lib/dragdrop";
  import { t } from "../../../lib/i18n.svelte";
  import { app } from "../../../lib/stores/app.svelte";
  import { toasts } from "../../../lib/stores/toasts.svelte";
  import ModpackDialog from "../../profiles/ModpackDialog.svelte";
  import { modsView } from "../mods-view.svelte";
  import AddModDialog from "./AddModDialog.svelte";

  let dropped = $state<{ paths: string[] } | null>(null);
  let dragging = $state(false);
  let modpackPath = $state<string | null>(null);
  let modpackOpen = $state(false);

  // Files dropped anywhere on the launcher open the Add mod dialog with every path. Inspecting is
  // read-only; the dialog's Install button waits for startup.
  $effect(() =>
    onFileDrop((e) => {
      dragging = e.type === "enter";
      if (e.type !== "drop" || e.paths.length === 0) return;
      const isPack = (p: string) => p.toLowerCase().endsWith(".qmpack");
      const mods = e.paths.filter((p) => !isPack(p));
      // A modpack has its own dialog, for one at a time, when no mods were dropped with it.
      if (mods.length === 0) {
        modpackPath = e.paths[0];
        modpackOpen = true;
      } else {
        dropped = { paths: mods };
        modsView.adding = true;
      }
      if (e.paths.length > Math.max(mods.length, 1)) toasts.info(t("mods.add_mod_dialog.pack_alone"));
    }),
  );
</script>

<AddModDialog
  bind:open={
    () => modsView.adding,
    (v) => {
      modsView.adding = v;
      if (!v) dropped = null;
    }
  }
  {dropped}
  {dragging}
/>
<ModpackDialog bind:open={modpackOpen} path={modpackPath} />
