<script lang="ts">
  // A tool's panels, handed to the frame's right pane for as long as the tool is in front.
  import { dock, type DockTab } from "../../lib/stores/dock.svelte";

  let { tabs }: { tabs: DockTab[] } = $props();

  $effect.pre(() => {
    const mine = tabs;
    dock.tabs = mine;
    return () => {
      if (dock.tabs === mine) dock.tabs = [];
    };
  });
</script>
