<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { call } from "../../lib/api";
  import { commands } from "../../lib/bindings";
  import type { Snippet } from "svelte";
  import { Button } from "../../components/ui";
  import { toasts } from "../../lib/stores/toasts.svelte";

  interface Props {
    label: string;
    value: string | null;
    /** `exe` picks mnb.exe; `dir` picks a folder. */
    kind: "exe" | "dir";
    disabled?: boolean;
    /** Called with a path the user picked or that was detected. */
    onchange: (path: string) => void;
    /** Finds the path automatically; null when nothing was found. */
    detect?: () => Promise<string | null>;
    /** Auto-detect is the main button of the row (first-run setup). */
    highlightDetect?: boolean;
    /** More buttons after Browse (and Auto-detect). */
    actions?: Snippet;
  }

  let { label, value, kind, disabled = false, onchange, detect, highlightDetect = false, actions }: Props = $props();

  let detecting = $state(false);

  async function browse() {
    let picked: string | undefined;
    try {
      [picked] = await call(
        commands.pathsPick({
          folders: kind === "dir",
          multiple: false,
          filter: kind === "dir" ? null : { name: "Mud and Blood", extensions: ["exe"] },
        }),
      );
    } catch {
      return;
    }
    if (picked) onchange(picked);
  }

  async function autoDetect() {
    if (!detect) return;
    detecting = true;
    try {
      const found = await detect();
      if (found === null) toasts.info(t("settings.path_field.not_found", { label }));
      else if (found !== value) onchange(found);
    } catch {
      // call() already reported it.
    } finally {
      detecting = false;
    }
  }
</script>

<div class="field" role="group" aria-label={label} data-setting={label}>
  <span class="label">{label}</span>
  <div class="buttons">
    {#if detect && highlightDetect}
      <Button size="sm" variant="primary" disabled={disabled || detecting} onclick={autoDetect}>{t("settings.path_field.auto_detect")}</Button>
    {/if}
    <Button size="sm" {disabled} onclick={browse}>{t("common.browse")}</Button>
    {#if detect && !highlightDetect}
      <Button size="sm" variant="ghost" disabled={disabled || detecting} onclick={autoDetect}>{t("settings.path_field.auto_detect")}</Button>
    {/if}
    {@render actions?.()}
  </div>
  <code class={["path", { unset: !value }]}>{value ?? t("settings.path_field.not_set")}</code>
</div>

<style>
  .field {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--qm-space-1) var(--qm-space-4);
  }

  .label {
    font-size: var(--qm-text-13);
  }

  .path {
    flex: 1 0 100%;
    min-width: 0;
    padding: 5px var(--qm-space-2);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-field);
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    overflow-wrap: anywhere;
  }

  .path.unset {
    color: var(--qm-text-muted);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-1);
  }
</style>
