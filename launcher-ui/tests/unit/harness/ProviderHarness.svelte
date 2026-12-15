<script lang="ts">
  import { Tooltip } from "bits-ui";
  import type { Component } from "svelte";

  interface Props {
    component: Component<any>;
    props?: Record<string, unknown>;
  }

  let { component: Inner, props = {} }: Props = $props();
</script>

<Tooltip.Provider delayDuration={400} skipDelayDuration={200}>
  <Inner {...props} />
</Tooltip.Provider>
