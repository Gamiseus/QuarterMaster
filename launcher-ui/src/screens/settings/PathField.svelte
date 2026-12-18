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

<div class="field" role="group" aria-label={label}>
  <span class="label">{label}</span>
  <code class={["path", { unset: !value }]}>{value ?? t("settings.path_field.not_set")}</code>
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
</div>

<style>
  .field {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: var(--qm-space-1) var(--qm-space-3);
    align-items: center;
  }

  .label {
    grid-column: 1 / -1;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .path {
    min-width: 0;
    padding: var(--qm-space-1) var(--qm-space-2);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    overflow-wrap: anywhere;
  }

  .path.unset {
    color: var(--qm-text-muted);
  }

  .buttons {
    display: flex;
    gap: var(--qm-space-2);
  }
</style>
