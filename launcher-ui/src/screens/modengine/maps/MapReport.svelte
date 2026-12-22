<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import { Badge } from "../../../components/ui";
  import type { MapPreview, MapSketch } from "../../../lib/bindings";
  import { closedAt } from "../../../lib/engine/maparea";
  import { groupColour } from "../../../lib/engine/mapedit";
  import { whyText } from "./why";

  interface Props {
    preview: MapPreview | null;
    /** The mod's map type as planned, when the map is one. */
    sketch: MapSketch | null;
  }

  let { preview, sketch }: Props = $props();

  const closed = $derived(preview ? closedAt(preview.areas, preview.end_line, preview.height) : null);
  const facts = $derived(
    sketch
      ? [
          t("modengine.maps_view.px_long", { n: sketch.length }),
          ...(sketch.start ? [t("modengine.maps_view.starts_as", { name: sketch.start })] : []),
          ...(sketch.background ? [t("modengine.maps_view.background", { name: sketch.background })] : []),
          ...(sketch.snow !== null ? [sketch.snow ? t("modengine.maps_view.snow") : t("modengine.maps_view.no_snow")] : []),
        ].join(", ")
      : "",
  );
</script>

<div class="report">
  {#if sketch}
    <section aria-label={t("modengine.maps_view.plan", { name: sketch.name })}>
      <h3>{t("modengine.maps_view.plan", { name: sketch.name })}</h3>
      <p>{facts}.{#if sketch.dropped > 0} {t("modengine.maps_view.dropped", { count: sketch.dropped })}{/if}</p>
      {#if sketch.notes.length > 0}
        <ul class="plain" aria-label={t("modengine.maps_view.checks")}>
          {#each sketch.notes as n, i (i)}<li><Badge tone={n.error ? "danger" : "warn"}>{n.error ? t("modengine.common.error") : t("settings.appearance_card.sample_check")}</Badge> {qm(n.message)}</li>{/each}
        </ul>
      {/if}
    </section>
  {/if}

  {#if preview && preview.groups.length > 0}
    <section>
      <h3>{t("modengine.maps_view.groups", { count: preview.groups.length })}</h3>
      <table aria-label={t("modengine.maps_view.groups_label")}>
        <thead>
          <tr><th>{t("modengine.maps_view.group")}</th><th class="n">{t("modengine.maps_view.placed")}</th><th class="n">{t("modengine.maps_view.wanted")}</th><th class="n">{t("modengine.maps_view.time_ms")}</th></tr>
        </thead>
        <tbody>
          {#each preview.groups as g (g.group)}
            {@const name = g.group.split(":").slice(2).join(" / ")}
            <tr class:short={g.short > 0}>
              <td><span class="dot" style:background={groupColour(name.split(" / ").pop() ?? name)} aria-hidden="true"></span>{name}</td>
              <td class="n">{g.placed}</td>
              <td class="n">{g.wanted}</td>
              <td class="n">{g.ms}</td>
            </tr>
            {#if g.short > 0}
              <tr class="why"><td colspan="4"><Badge tone="warn">{t("modengine.maps_view.no_room_n", { count: g.short })}</Badge> {g.why ? whyText(g.why) : ""}</td></tr>
            {/if}
          {/each}
        </tbody>
      </table>
    </section>
  {/if}

  {#if closed !== null}
    <p><Badge tone="warn">{t("modengine.maps_view.note")}</Badge> {t("modengine.maps_view.closed_off", { px: closed })}</p>
  {/if}

  {#if preview && preview.warnings.length > 0}
    <section>
      <h3>{t("modengine.maps_view.notes", { count: preview.warnings.length })}</h3>
      <ul class="plain" aria-label={t("modengine.maps_view.what_the_game_and_quartermaster")}>
        {#each preview.warnings as w, i (i)}<li><Badge tone="warn">{t("modengine.maps_view.note")}</Badge> {qm(w)}</li>{/each}
      </ul>
    </section>
  {/if}

  <p class="about">{t("modengine.maps_view.built_and_drawn_by_the")}</p>
</div>

<style>
  .report {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-3);
    font-size: var(--qm-text-13);
  }

  section {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
  }

  h3 {
    margin: 0;
    font-size: var(--qm-text-12);
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  p {
    margin: 0;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--qm-text-12);
  }

  th,
  td {
    padding: 2px var(--qm-space-1);
    text-align: left;
  }

  th {
    color: var(--qm-text-muted);
    font-weight: 400;
    border-bottom: 1px solid var(--qm-border);
  }

  .n {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  tr.why td {
    padding-left: calc(var(--qm-space-1) + 1rem);
    color: var(--qm-text-muted);
  }

  .dot {
    display: inline-block;
    width: 0.55rem;
    height: 0.55rem;
    margin-right: var(--qm-space-1);
    border-radius: 50%;
  }

  .plain {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .about {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }
</style>
