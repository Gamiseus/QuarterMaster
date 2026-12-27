<script lang="ts">
  import iconUrl from "../assets/app-icon.svg";
  import SearchBox from "./SearchBox.svelte";
  import WindowControls from "./WindowControls.svelte";
</script>

<header class="titlebar" data-tauri-drag-region>
  <img class="icon" src={iconUrl} alt="QuarterMaster" data-tauri-drag-region />
  <SearchBox />
  <WindowControls />
</header>

<style>
  .titlebar {
    display: grid;
    flex: none;
    grid-template-columns: minmax(0, 1fr) minmax(128px, 416px) minmax(0, 1fr);
    align-items: center;
    height: max(var(--qm-titlebar-h), calc(var(--qm-row-h) + 6px));
    padding-left: 10px;
    border-bottom: 1px solid var(--qm-border);
    background: var(--qm-canvas);
    user-select: none;
  }

  .icon {
    width: 18px;
    height: 18px;
  }
</style>
