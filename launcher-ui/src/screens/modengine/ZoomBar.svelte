<script lang="ts">
  // A picture's zoom: out, how much, in, and what fits it to the view or shows it at the game's size.
  import { t } from "../../lib/i18n.svelte";
  import { Button } from "../../components/ui";
  import { ZOOMS } from "../../lib/engine/sprites";

  interface Props {
    zoom: number;
    canvas: { zoomBy: (dir: 1 | -1) => void; zoomTo: (z: number) => void; fit: () => void } | null;
  }

  let { zoom, canvas }: Props = $props();
</script>

<div class="zoom" role="group" aria-label={t("modengine.sprite_view.zoom")}>
  <Button size="sm" variant="ghost" aria-label={t("modengine.sprite_view.zoom_out")} title={t("modengine.sprite_view.zoom_out")} disabled={zoom <= ZOOMS[0]} onclick={() => canvas?.zoomBy(-1)}>-</Button>
  <span aria-live="polite">{Math.round(zoom * 100)}%</span>
  <Button size="sm" variant="ghost" aria-label={t("modengine.sprite_view.zoom_in")} title={t("modengine.sprite_view.zoom_in")} disabled={zoom >= ZOOMS[ZOOMS.length - 1]} onclick={() => canvas?.zoomBy(1)}>+</Button>
  <Button size="sm" variant="ghost" onclick={() => canvas?.fit()}>{t("modengine.sprite_view.fit")}</Button>
  <Button size="sm" variant="ghost" onclick={() => canvas?.zoomTo(1)}>{t("modengine.sprite_view.game_size")}</Button>
</div>

<style>
  .zoom {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  span {
    min-width: 3.4em;
    font-size: var(--qm-text-12);
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
</style>
