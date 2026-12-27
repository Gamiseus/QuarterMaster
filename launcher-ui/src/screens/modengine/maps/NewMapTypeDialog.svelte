<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Button, Callout, Checkbox, Dialog, TextField } from "../../../components/ui";
  import { call, errorText } from "../../../lib/api";
  import { commands } from "../../../lib/bindings";
  import { idFrom } from "../../../lib/engine/newthing";
  import { NAME_RE } from "../../../lib/engine/mapedit";

  interface Props {
    open: boolean;
    folder: string;
    /** The mod's map types' keys, which a new one can't take. */
    taken: string[];
    /** Made: its key. */
    oncreated: (key: string) => void;
  }

  let { open = $bindable(), folder, taken, oncreated }: Props = $props();

  let key = $state("");
  let name = $state("");
  /** The key is made from the name until it is typed. */
  let ownKey = $state(false);
  let fightOn = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  // Each time it opens: empty again.
  $effect(() => {
    if (!open) return;
    key = "";
    name = "";
    ownKey = false;
    fightOn = false;
    error = null;
  });

  const problem = $derived(key === "" ? null : !NAME_RE.test(key) ? t("modengine.maps_editor.name_rule") : taken.includes(key) ? t("modengine.maps_editor.new_taken") : null);

  async function create() {
    if (!key || problem) return;
    busy = true;
    error = null;
    try {
      const json = JSON.stringify(name.trim() ? { name: name.trim() } : {});
      await call(commands.engineMapTypeSave(folder, key, json, fightOn), { expect: ["invalid_input", "not_found"] });
      open = false;
      oncreated(key);
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:open title={t("modengine.maps_editor.new_title")} description={t("modengine.maps_editor.new_text")} dismissible={!busy}>
  <form
    class="form"
    onsubmit={(e) => {
      e.preventDefault();
      void create();
    }}
  >
    <TextField label={t("modengine.maps_editor.new_name")} placeholder={t("modengine.maps_editor.new_name_hint")} data-autofocus bind:value={() => name, (v) => ((name = v), !ownKey && (key = idFrom(v)))} />
    <TextField label={t("modengine.maps_editor.new_key")} placeholder={t("modengine.maps_editor.name_rule")} bind:value={() => key, (v) => ((key = v), (ownKey = v !== ""))} aria-invalid={problem !== null} />
    {#if problem}<p class="problem" role="alert">{problem}</p>{/if}
    <Checkbox label={t("modengine.maps_editor.new_fight_on")} bind:checked={fightOn} />
    {#if error}<Callout tone="danger">{error}</Callout>{/if}
    <div class="buttons">
      <Button variant="ghost" onclick={() => (open = false)} disabled={busy}>{t("common.cancel")}</Button>
      <Button type="submit" variant="primary" disabled={!key || problem !== null || busy}>{t("modengine.maps_editor.new_create")}</Button>
    </div>
  </form>
</Dialog>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
  }

  .problem {
    margin: calc(-1 * var(--qm-space-2)) 0 0;
    color: var(--qm-danger);
    font-size: var(--qm-text-12);
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--qm-space-2);
  }
</style>
