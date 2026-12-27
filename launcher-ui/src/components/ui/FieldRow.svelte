<script lang="ts">
  import type { Snippet } from "svelte";

  interface Props {
    label: string;
    help?: string;
    class?: string;
    /** The control; give it its own accessible label. */
    children?: Snippet;
  }

  let { label, help, class: className = "", children }: Props = $props();

  const uid = $props.id();
</script>

<!-- One setting: its name on the left, the control and its help on the right; stacked when narrow. -->
<div
  class={["qm-field-row", className]}
  role="group"
  data-setting={label}
  aria-labelledby="{uid}-label"
  aria-describedby={help ? `${uid}-help` : undefined}
>
  <div class="inner">
    <span class="label" id="{uid}-label">{label}</span>
    <div class="control">{@render children?.()}</div>
    {#if help}<span class="qm-muted help" id="{uid}-help">{help}</span>{/if}
  </div>
</div>

<style>
  .qm-field-row {
    container-type: inline-size;
    padding: 7px 0;
  }

  /* A line between one setting and the next. */
  :global(.qm-field-row + .qm-field-row) {
    border-top: 1px solid var(--qm-border);
  }

  /* The box around them has its own room at the top and the bottom. */
  :global(.qm-section > .inside > .qm-field-row:first-child) {
    padding-top: 0;
  }

  :global(.qm-section > .inside > .qm-field-row:last-child) {
    padding-bottom: 0;
  }

  .inner {
    display: grid;
    gap: 3px var(--qm-space-4);
  }

  .label {
    font-size: var(--qm-text-13);
  }

  .help {
    max-width: 60ch;
    font-size: var(--qm-text-12);
  }

  .control {
    display: flex;
    align-items: center;
    min-width: 0;
  }

  @container (min-width: 28em) {
    .inner {
      grid-template-columns: minmax(0, 11.5em) minmax(0, 1fr);
    }

    /* A long name runs down beside the help, so the help stays right under the control. */
    .label {
      grid-row: span 2;
      padding-top: calc((var(--qm-row-h) - 1.5em) / 2);
    }

    .control {
      min-height: var(--qm-row-h);
    }

    .help {
      grid-column: 2;
    }

    /* A tick with nothing else has its help beside it, not under it. */
    .inner:has(> .control > :global(.field:only-child > .qm-check:first-child)):has(> .help) {
      grid-template-columns: minmax(0, 11.5em) auto minmax(0, 1fr);

      > * {
        grid-row: 1;
        align-self: start;
      }

      .help {
        grid-column: 3;
        margin-left: calc(var(--qm-space-2) * -1);
        padding-block: calc((var(--qm-row-h) - 1.5em) / 2);
      }
    }
  }
</style>
