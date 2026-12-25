<script lang="ts">
  // The buttons of a dialog that makes images; it asks before a file of the mod is written over.
  import { t } from "../../../lib/i18n.svelte";
  import { Button, ConfirmDialog } from "../../../components/ui";
  import { engine } from "../../../lib/stores/engine.svelte";

  interface Props {
    /** The files it writes. */
    files: string[];
    label: string;
    /** What it makes is not there yet, or has no name. */
    disabled: boolean;
    saving: boolean;
    saved: boolean;
    onsave: () => void;
    onclose: () => void;
  }

  let { files, label, disabled, saving, saved, onsave, onclose }: Props = $props();

  let asking = $state(false);
  const there = $derived.by(() => {
    const wanted = new Set(files.map((f) => f.trim().replaceAll("\\", "/").toLowerCase()));
    return engine.tree.filter((e) => !e.folder && wanted.has(e.path.toLowerCase())).map((e) => e.path);
  });
</script>

<Button variant="ghost" onclick={onclose}>{saved ? t("common.done") : t("common.cancel")}</Button>
<Button variant="primary" disabled={disabled || saving} aria-busy={saving} onclick={() => (there.length > 0 ? (asking = true) : onsave())}>{saving ? t("common.saving") : label}</Button>

<ConfirmDialog
  bind:open={asking}
  title={t("modengine.maker.replace_title", { count: there.length })}
  body={`${there.slice(0, 5).join(", ")}${there.length > 5 ? ", ..." : ""}. ${t("modengine.maker.replace_text")}`}
  confirmLabel={t("modengine.maker.replace", { count: there.length })}
  onconfirm={onsave}
/>
