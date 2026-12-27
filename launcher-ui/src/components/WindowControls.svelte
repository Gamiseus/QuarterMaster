<script lang="ts">
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { t } from "../lib/i18n.svelte";
  import { isLight, otherLook } from "../lib/settings/look.svelte";
  import { app } from "../lib/stores/app.svelte";
  import { IconLook } from "./icons";
  import { IconButton } from "./ui";

  // Resolved per click so module load works outside Tauri.
  function win(action: "minimize" | "toggleMaximize" | "close") {
    getCurrentWindow()
      [action]()
      .catch((e: unknown) => console.error(`window ${action} failed`, e));
  }
</script>

<div class="controls" data-tauri-drag-region>
  <IconButton
    icon={IconLook}
    label={isLight(app.settings?.theme) ? t("components.title_bar.dark_look") : t("components.title_bar.light_look")}
    disabled={!app.startupDone}
    onclick={() => void app.updateSettings({ theme: otherLook(app.settings?.theme) }).catch(() => {})}
  />
  <button type="button" aria-label={t("components.title_bar.minimize")} onclick={() => win("minimize")}>
    <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0 5.5h10" /></svg>
  </button>
  <button type="button" aria-label={t("components.title_bar.maximize")} onclick={() => win("toggleMaximize")}>
    <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M.5.5h9v9h-9z" /></svg>
  </button>
  <button type="button" class="close" aria-label={t("common.close")} onclick={() => win("close")}>
    <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0 0l10 10M10 0L0 10" /></svg>
  </button>
</div>

<style>
  .controls {
    display: flex;
    align-items: center;
    justify-self: end;
    height: 100%;
  }

  .controls > :global(.icon-btn) {
    margin-right: var(--qm-space-2);
  }

  .controls > button {
    display: grid;
    place-items: center;
    width: 46px;
    height: 100%;
    border: 0;
    background: transparent;
  }

  .controls > button:hover {
    background: var(--qm-raised);
  }

  .controls > button.close:hover {
    background: #c42b1c;
    color: #fff;
  }

  .controls > button:focus-visible {
    box-shadow: inset 0 0 0 2px var(--qm-text);
  }

  svg {
    width: 10px;
    height: 10px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1;
  }
</style>
