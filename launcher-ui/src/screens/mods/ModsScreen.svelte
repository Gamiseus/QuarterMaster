<script lang="ts">
  import { app } from "../../lib/stores/app.svelte";
  import BrowseTab from "./browse/BrowseTab.svelte";
  import InstalledTab from "./InstalledTab.svelte";
  import PatchesTab from "./patches/PatchesTab.svelte";
</script>

<!-- Mods, Browse and Patches; each lays out its own scroll regions. -->
{#if app.page === "browse"}
  <BrowseTab />
{:else if app.page === "patches"}
  <PatchesTab />
{:else}
  <InstalledTab />
{/if}
