<script lang="ts" module>
  // The qm.toml schema as QuarterMaster writes it (qm schema): the panel's keys, help and ranges.
  import qmSchema from "../../../../../schemas/qm.schema.json";
  import { fieldsOf, type Field } from "../../../lib/engine/mapedit";

  type Node = { [k: string]: unknown };
  const root = qmSchema as unknown as { properties: { map_types: { additionalProperties: Node } }; definitions: Node };
  const defs = root.definitions;
  const mapType = root.properties.map_types.additionalProperties;
  const group = defs.map_group as { properties: { members: { items: Node } } };
  const typeProps = (mapType.properties ?? {}) as { fixed?: { items?: Node }; areas?: { items?: Node } };
  const AREA_FIELDS = fieldsOf(typeProps.areas?.items, defs);

  const TYPE_FIELDS = fieldsOf(mapType, defs).filter((f) => f.key !== "groups" && f.key !== "fixed" && f.key !== "areas");
  // members, children and near have their own places in the panel.
  const GROUP_FIELDS = fieldsOf(group as Node, defs).filter((f) => !["members", "children", "near"].includes(f.key));
  const MEMBER_FIELDS = fieldsOf(group.properties.members.items, defs);
  const FIXED_OWN = fieldsOf(typeProps.fixed?.items, defs);
  const FIXED_FIELDS: Field[] = [...FIXED_OWN, ...MEMBER_FIELDS.filter((m) => !FIXED_OWN.some((f) => f.key === m.key))].filter((f) => f.key !== "group");
  /** A slot a group fills: its place and what varies it, not a piece's own keys. */
  const SLOT_FIELDS: Field[] = FIXED_OWN.filter((f) => f.key !== "group");
  /** Each entry's keys, by the map type's list it is in (roads, buildings, objects). */
  const ENTRY_FIELDS: Record<string, Field[]> = Object.fromEntries(
    fieldsOf(mapType, defs)
      .filter((f) => f.kind === "list" && ["roads", "buildings", "objects"].includes(f.key))
      .map((f) => [f.key, f.item?.fields ?? []]),
  );
</script>

<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Badge, Button } from "../../../components/ui";
  import type { MapGroupReport, MapPieceMark } from "../../../lib/bindings";
  import { BOX_KEYS, CIRCLE_KEYS, isCircle } from "../../../lib/engine/maparea";
  import { AREA_SECTIONS, FIXED_SECTIONS, GROUP_SECTIONS, MEMBER_SECTIONS, TYPE_SECTIONS, getAt, groupTree, kindOf, memberLabel, pathOfPiece, priorityOf, slotKind, summaryOf, type Obj } from "../../../lib/engine/mapedit";
  import { mapEdits } from "../../../lib/stores/mapedits.svelte";
  import FieldSections from "./FieldSections.svelte";
  import GroupShape from "./GroupShape.svelte";
  import { whyText } from "./why";

  interface Props {
    /** The piece picked on the preview, if any. */
    picked: MapPieceMark | null;
    /** What the group shown put down in the last build. */
    report: MapGroupReport | null;
    /** The map's length, for the curve along it. */
    length: number;
  }

  let { picked, report, length }: Props = $props();

  let query = $state("");
  let renameError = $state<string | null>(null);

  const sel = $derived(mapEdits.sel);
  const kind = $derived(mapEdits.kind);
  const groupPath = $derived(mapEdits.groupPath);
  const spec = $derived(groupPath ? ((getAt(mapEdits.doc, groupPath) as Obj | undefined) ?? null) : null);
  const name = $derived(groupPath ? String(groupPath[groupPath.length - 1]) : "");
  const member = $derived(kind === "member" || kind === "fixed" || kind === "area" ? getAt(mapEdits.doc, sel) : undefined);
  /** The picked piece's member (or fixed placement) by what the outline calls it. */
  const pickedName = $derived.by(() => {
    if (!picked) return "";
    const p = pathOfPiece(mapEdits.doc, picked);
    if (picked.entry) return summaryOf(getAt(mapEdits.doc, [picked.entry.list, picked.entry.index]));
    return p && kindOf(p) !== "group" ? memberLabel(getAt(mapEdits.doc, p), Number(p[p.length - 1])) : picked.member;
  });

  const groupNames = $derived(groupTree(mapEdits.doc).map((n) => n.name));
  const ENTRY_TITLE: Record<string, string> = {
    roads: "modengine.maps_editor.entry_road",
    buildings: "modengine.maps_editor.entry_buildings",
    objects: "modengine.maps_editor.entry_objects",
  };
  const ENTRY_HELP: Record<string, string> = {
    roads: "modengine.maps_editor.entry_road_help",
    buildings: "modengine.maps_editor.entry_buildings_help",
    objects: "modengine.maps_editor.entry_objects_help",
  };

  function rename(e: Event & { currentTarget: HTMLInputElement }) {
    const why = mapEdits.renameGroup(e.currentTarget.value.trim());
    renameError = why === "name" ? t("modengine.maps_editor.name_rule") : why === "taken" ? t("modengine.maps_editor.name_taken") : null;
    if (why) e.currentTarget.value = name;
  }
  $effect(() => {
    void name;
    renameError = null;
  });
</script>

<div class="props">
  {#if picked}
    <div class="picked" role="status">
      <span class="what">{t("modengine.maps_editor.picked", { name: pickedName, group: picked.entry ? t(ENTRY_TITLE[picked.entry.list] ?? "modengine.maps_editor.entry_objects").toLowerCase() : picked.group.split(":").slice(2).join(" / ") || t("modengine.maps_editor.fixed_pieces") })}</span>
      {#if picked.fixed === null && !picked.entry}
        <Button size="sm" variant="ghost" title={t("modengine.maps_editor.pin_title")} onclick={() => mapEdits.pin(picked)}>{t("modengine.maps_editor.pin")}</Button>
      {/if}
    </div>
  {/if}

  <input class="search" type="search" placeholder={t("modengine.maps_editor.find_setting")} aria-label={t("modengine.maps_editor.find_setting")} bind:value={query} />

  {#if kind === "type"}
    <h3>{t("modengine.maps_editor.map_type", { name: mapEdits.key })}</h3>
    <FieldSections fields={TYPE_FIELDS} layout={TYPE_SECTIONS} path={[]} {query} />
  {:else if kind === "group" && spec && groupPath}
    <h3>{t("modengine.maps_editor.group", { name })}</h3>
    <div class="head-row">
      <label class="name">
        <span>{t("modengine.maps_editor.name")}</span>
        <input value={name} aria-label={t("modengine.maps_editor.rename")} aria-invalid={renameError !== null} onchange={rename} />
      </label>
      <span class="order" title={t("modengine.maps_editor.order_title")}>
        {t("modengine.maps_editor.priority", { n: priorityOf(spec) })}
        <Button size="sm" variant="ghost" title={t("modengine.maps_editor.earlier_title")} onclick={() => mapEdits.nudge(5)}>{t("modengine.maps_editor.earlier")}</Button>
        <Button size="sm" variant="ghost" title={t("modengine.maps_editor.later_title")} onclick={() => mapEdits.nudge(-5)}>{t("modengine.maps_editor.later")}</Button>
      </span>
    </div>
    {#if renameError}<p class="error" role="alert">{renameError}</p>{/if}
    {#if report}
      <p class="report" role="status">
        {t("modengine.maps_editor.report_line", { placed: report.placed, wanted: report.wanted })}
        {#if report.short > 0}<Badge tone="warn">{t("modengine.maps_view.no_room_n", { count: report.short })}</Badge> {whyText(report.why ?? "")}{/if}
      </p>
    {/if}
    <GroupShape {spec} path={groupPath} {length} />
    <FieldSections fields={GROUP_FIELDS} layout={GROUP_SECTIONS} path={groupPath} {query} />
  {:else if kind === "member" && groupPath}
    <h3>{t("modengine.maps_editor.member_of", { name: memberLabel(member, Number(sel[sel.length - 1])), group: name })}</h3>
    <FieldSections fields={MEMBER_FIELDS} layout={MEMBER_SECTIONS} path={sel} {query} />
  {:else if kind === "fixed" && member !== undefined}
    {@const slot = slotKind(member) === "group"}
    {@const group = slot && member !== null && typeof member === "object" && !Array.isArray(member) ? String(member.group) : ""}
    <h3>{t("modengine.maps_editor.fixed", { n: Number(sel[1]) + 1 })} {slot ? t("modengine.maps_editor.slot_of", { group }) : memberLabel(member, Number(sel[1]))}</h3>
    <!-- What goes here: a piece of its own, or one of a group's, picked for each seed by weight. -->
    <fieldset class="what">
      <legend>{t("modengine.maps_editor.what_goes")}</legend>
      <label><input type="radio" name="what-goes" checked={!slot} onchange={() => mapEdits.setSlot(null)} />{t("modengine.maps_editor.what_piece")}</label>
      <label>
        <input type="radio" name="what-goes" checked={slot} disabled={groupNames.length === 0} onchange={() => mapEdits.setSlot(groupNames[0] ?? null)} />{t("modengine.maps_editor.what_group")}
      </label>
      {#if slot}
        <select aria-label={t("modengine.maps_editor.what_group_pick")} value={group} onchange={(e) => mapEdits.setSlot(e.currentTarget.value)}>
          {#each groupNames as g (g)}<option value={g}>{g}</option>{/each}
          {#if !groupNames.includes(group)}<option value={group}>{group}</option>{/if}
        </select>
      {/if}
      <p class="hint">{slot ? t("modengine.maps_editor.what_group_help") : groupNames.length === 0 ? t("modengine.maps_editor.what_no_groups") : t("modengine.maps_editor.what_piece_help")}</p>
    </fieldset>
    <FieldSections fields={slot ? SLOT_FIELDS : FIXED_FIELDS} layout={slot ? FIXED_SECTIONS : [...FIXED_SECTIONS, ...MEMBER_SECTIONS.filter(([id]) => id !== "placed")]} path={sel} {query} />
  {:else if kind === "area" && member !== null && typeof member === "object" && !Array.isArray(member)}
    {@const circle = isCircle(member)}
    <h3>{t("modengine.maps_editor.area_title", { name: typeof member.name === "string" ? member.name : typeof member.kind === "string" ? member.kind : String(Number(sel[1]) + 1) })}</h3>
    <fieldset class="what">
      <legend>{t("modengine.maps_editor.area_shape")}</legend>
      <label><input type="radio" name="area-shape" checked={!circle} onchange={() => circle && mapEdits.turnArea()} />{t("modengine.maps_editor.area_box")}</label>
      <label><input type="radio" name="area-shape" checked={circle} onchange={() => !circle && mapEdits.turnArea()} />{t("modengine.maps_editor.area_circle")}</label>
      <p class="hint">{t("modengine.maps_editor.area_help")}</p>
    </fieldset>
    <FieldSections fields={AREA_FIELDS.filter((f) => !(circle ? BOX_KEYS : CIRCLE_KEYS).includes(f.key))} layout={AREA_SECTIONS} path={sel} {query} />
  {:else if kind === "entry"}
    {@const list = String(sel[0])}
    <h3>{t(ENTRY_TITLE[list] ?? "modengine.maps_editor.entries_objects")} {Number(sel[1]) + 1}</h3>
    <p class="hint">{t(ENTRY_HELP[list] ?? "modengine.maps_editor.entry_objects_help")}</p>
    <FieldSections fields={ENTRY_FIELDS[list] ?? []} layout={[["entry", (ENTRY_FIELDS[list] ?? []).map((f) => f.key)]]} path={sel} {query} />
  {/if}
</div>

<style>
  .props {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
  }

  /* A key keeps its case: the app's stencil headings would upper-case it. */
  h3 {
    margin: 0;
    font-family: var(--qm-font-sans);
    font-size: var(--qm-text-14);
    letter-spacing: normal;
    text-transform: none;
  }

  .search {
    width: 100%;
  }

  .picked {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    padding: var(--qm-space-1) var(--qm-space-2);
    border: 1px solid var(--qm-border);
    border-left: 3px solid var(--qm-accent);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-raised);
    font-size: var(--qm-text-12);
  }

  .picked .what {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .head-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .name {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--qm-space-2);
    min-width: 10rem;
    font-size: var(--qm-text-12);
  }

  .name span {
    color: var(--qm-text-muted);
  }

  .name input {
    flex: 1;
    min-width: 0;
    font-family: var(--qm-font-mono);
  }

  .order {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-1);
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .report {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-1) var(--qm-space-2);
    margin: 0;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .what {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-1) var(--qm-space-3);
    margin: 0;
    padding: var(--qm-space-2);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    font-size: var(--qm-text-12);
  }

  .what legend {
    padding: 0 var(--qm-space-1);
    font-weight: 600;
  }

  .what label {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .what select {
    flex: 1 1 8rem;
  }

  .hint {
    flex-basis: 100%;
    margin: 0;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .error {
    margin: 0;
    color: var(--qm-danger);
    font-size: var(--qm-text-12);
  }
</style>
