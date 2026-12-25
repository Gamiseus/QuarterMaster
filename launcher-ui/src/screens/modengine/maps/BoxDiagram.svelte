<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";

  interface Props {
    /** The box: along from x0 to x1, down from y0 to y1, in game pixels. */
    x0: number;
    x1: number;
    y0: number;
    y1: number;
    length: number;
    height?: number;
  }

  let { x0, x1, y0, y1, length, height = 720 }: Props = $props();

  const L = $derived(Math.max(1, length));
  const pct = (v: number, of: number) => Math.min(100, Math.max(0, (v / of) * 100));
  const box = $derived({ x: pct(Math.min(x0, x1), L), w: pct(Math.abs(x1 - x0), L), y: pct(Math.min(y0, y1), height), h: pct(Math.abs(y1 - y0), height) });
</script>

<!-- The whole map squeezed into a strip, start on the left; the box where pieces may go. -->
<div class="diagram" role="img" aria-label={t("modengine.maps_editor.box_label", { x0, x1, y0, y1 })}>
  <span class="box" style:left={`${box.x}%`} style:width={`${box.w}%`} style:top={`${box.y}%`} style:height={`${box.h}%`}></span>
  <span class="edge start" aria-hidden="true">{t("modengine.maps_editor.box_start")}</span>
  <span class="edge end" aria-hidden="true">{t("modengine.maps_editor.box_end")}</span>
</div>

<style>
  .diagram {
    position: relative;
    height: calc(var(--qm-text-13) * 3.1);
    margin: 2px 0 var(--qm-space-1);
    overflow: hidden;
    border: 1px solid var(--qm-border-strong);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-raised);
  }

  .box {
    position: absolute;
    min-width: 2px;
    min-height: 2px;
    border: 1px solid var(--qm-accent);
    background: color-mix(in srgb, var(--qm-accent) 30%, transparent);
  }

  .edge {
    position: absolute;
    bottom: 1px;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    line-height: 1;
  }

  .start {
    left: 3px;
  }

  .end {
    right: 3px;
  }
</style>
