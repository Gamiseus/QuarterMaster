<script lang="ts">
  import { Tooltip as BitsTooltip } from "bits-ui";
  import { Dialog } from "../../../src/components/ui";

  let outer = $state(false);
  let inner = $state(false);
  let busy = $state(false);
</script>

<BitsTooltip.Provider>
<button type="button" onclick={() => (outer = true)}>Open outer</button>
<Dialog bind:open={outer} title="Outer">
  <!-- Disabled while the inner dialog is open, as a button is while its work runs: focus can't return to it. -->
  <button type="button" disabled={busy} onclick={() => ((busy = true), (inner = true))}>Open inner</button>
</Dialog>
<Dialog bind:open={inner} title="Inner">
  <input aria-label="Code" />
</Dialog>
</BitsTooltip.Provider>
