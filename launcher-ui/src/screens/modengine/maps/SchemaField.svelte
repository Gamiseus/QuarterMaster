<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { IconButton } from "../../../components/ui";
  import { IconClose, IconLock, IconUnlock } from "../../../components/icons";
  import { GIVES_WAY, GROUP_REFS, sharesOf, axisRange, getAt, groupTree, labelOf, missingOf, pairsOf, shownFields, startOf, variantOf, type Field, type Json, type Obj, type Pair, type Path } from "../../../lib/engine/mapedit";
  import { listOf, listText } from "../../../lib/engine/inspect";
  import { editDoc } from "../../../lib/engine/editdoc";
  import { mapEdits } from "../../../lib/stores/mapedits.svelte";
  import BoxDiagram from "./BoxDiagram.svelte";
  import FreeValue from "./FreeValue.svelte";
  import ListField from "./ListField.svelte";
  import MapField from "./MapField.svelte";
  import NumberList from "./NumberList.svelte";
  import RangePair from "./RangePair.svelte";
  import SchemaField from "./SchemaField.svelte";

  interface Props {
    /** The key shown; with table set instead, a table's keys laid out (a list's item, say). */
    field?: Field;
    table?: { fields: Field[]; path: Path; on: string; within: string };
    /** The object the field is a key of. */
    path?: Path;
    /** The depth of the object the panel shows: a reset takes away tables it leaves empty, down to it. */
    keep: number;
    /** The key of the table the field is in ("area"), for the map's axes and group names. */
    parent?: string;
    /** The parent's name, before the field's in the control's accessible name ("area from"). */
    within?: string;
  }

  let { field = { key: "", kind: "object", help: "" }, table, path = [], keep, parent = "", within = "" }: Props = $props();

  const edits = editDoc(mapEdits);
  /** The map is built anew while a slider moves; elsewhere each change is a step of its own, so only
   * where it is let go counts. */
  const live = edits === mapEdits;

  /** Its accessible name, in the words its label shows ("Clumps count"), so voice control finds it. */
  const label = $derived(within ? `${within} ${labelOf(field.key).toLowerCase()}` : labelOf(field.key));
  const at = $derived([...path, field.key]);
  const value = $derived(getAt(edits.doc, at));
  const isSet = $derived(value !== undefined);
  /** Text typed in the JSON box that isn't JSON: kept on show until it is fixed. */
  let bad = $state(false);
  let helpOpen = $state(false);
  /** The help is longer than its two lines: a button shows the rest. */
  let clamped = $state(false);
  let helpEl = $state<HTMLElement>();
  const uid = $props.id();
  const helpId = `${uid}-help`;
  $effect(() => {
    const el = helpEl;
    if (!el) return;
    const check = () => {
      if (!helpOpen) clamped = el.scrollHeight > el.clientHeight + 1;
    };
    check();
    const ro = new ResizeObserver(check);
    ro.observe(el);
    return () => ro.disconnect();
  });

  const put = (v: Json | undefined) => (v === undefined ? edits.unset(at, keep) : edits.set(at, v));

  /** The map type's groups: what a key naming a group is picked from. */
  const groupNames = $derived(groupTree(edits.doc).map((n) => n.name));
  const namesGroup = $derived(edits === mapEdits && (GROUP_REFS.has(parent ? `${parent}.${field.key}` : field.key) || GROUP_REFS.has(field.key)));
  /** link.to names another hand placement: picked from those with a name. */
  const placementNames = $derived.by(() => {
    if (!(parent === "link" && field.key === "to")) return null;
    const fixed = Array.isArray(edits.doc.fixed) ? edits.doc.fixed : [];
    return fixed.flatMap((f) => (f !== null && typeof f === "object" && !Array.isArray(f) && typeof f.name === "string" ? [f.name] : []));
  });
  const missing = $derived(missingOf(field, value));
  /** A member's weight: its share of the group's picks, beside it. */
  const share = $derived.by(() => {
    if (field.key !== "weight" || path[path.length - 2] !== "members") return null;
    const list = getAt(edits.doc, path.slice(0, -1));
    const all = sharesOf(list);
    const i = Number(path[path.length - 1]);
    return Array.isArray(list) && list.length > 1 && Number.isFinite(all[i]) ? Math.round(all[i]) : null;
  });
  /** The map type's height: locked until unlocked by hand (a taller map needs a mod to show it). */
  const lockable = $derived(edits === mapEdits && field.key === "height" && path.length === 0);
  const locked = $derived(lockable && edits.heightLocked);
  /** What the control's help is, for screen readers. */
  const describe = $derived(field.help ? helpId : undefined);
  /** Pixels, for a key measured on the map. */
  const unitOf = (f: Field) => (axisRange(parent, f.key, edits.length, edits.height) ? t("modengine.maps_editor.px") : "");
  /** Another key of its table that the generator reads in its place, when set. */
  const overruled = $derived(GIVES_WAY[field.key] !== undefined && getAt(edits.doc, [...path, GIVES_WAY[field.key]]) !== undefined ? GIVES_WAY[field.key] : null);

  /** The spans among a table's keys (from and to, min and max), each shown as one row. */
  function layoutOf(fields: Field[]): { field?: Field; pair?: Pair }[] {
    const pairs = pairsOf(fields);
    const his = new Set(pairs.map((p) => p.hi.key));
    const rows = fields.filter((f) => !his.has(f.key)).map((f) => ({ field: f, pair: pairs.find((p) => p.lo.key === f.key) }));
    // { average, min, max }: the average first, its bounds after.
    return [...rows.filter((r) => r.pair?.lo.key !== "min"), ...rows.filter((r) => r.pair?.lo.key === "min")];
  }
  /** A table that is one span only (edge_distance = { min, max }): one row, not a box of rows. */
  const lone = $derived.by(() => {
    if (field.kind !== "object") return null;
    const fs = shownFields(field, value);
    const ps = pairsOf(fs);
    return ps.length === 1 && fs.length === 2 ? ps[0] : null;
  });
  /** Its box on the map, for an area or a rect: both spans measured on the map. */
  const box = $derived.by(() => {
    if (field.kind !== "object") return null;
    const ps = pairsOf(shownFields(field, value));
    const L = edits.length;
    const H = edits.height;
    const along = ps.find((p) => (p.lo.key === "from" || p.lo.key === "x0") && axisRange(field.key, p.lo.key, L, H));
    const down = ps.find((p) => (p.lo.key === "top" || p.lo.key === "y0") && axisRange(field.key, p.lo.key, L, H));
    if (!along || !down) return null;
    const o = (value && typeof value === "object" && !Array.isArray(value) ? value : {}) as Obj;
    const n = (k: string, d: number) => (typeof o[k] === "number" ? (o[k] as number) : d);
    return { x0: n(along.lo.key, 0), x1: n(along.hi.key, L), y0: n(down.lo.key, 0), y1: n(down.hi.key, H) };
  });
  /** The words of a span's row, and its help. */
  const PAIR_LABELS: Record<string, string> = {
    from: "modengine.maps_editor.pair_along",
    x0: "modengine.maps_editor.pair_along",
    top: "modengine.maps_editor.pair_down",
    y0: "modengine.maps_editor.pair_down",
    min: "modengine.maps_editor.pair_min_max",
  };
  const PAIR_HELP: Record<string, string> = {
    from: "modengine.maps_editor.pair_along_help",
    x0: "modengine.maps_editor.pair_along_help",
    top: "modengine.maps_editor.pair_down_help",
    y0: "modengine.maps_editor.pair_down_help",
  };
  function pairHelp(p: Pair, on: string): string {
    const k = PAIR_HELP[p.lo.key];
    if (k && axisRange(on, p.lo.key, edits.length, edits.height)) return t(k, { length: Math.round(edits.length), height: Math.round(edits.height) });
    return [p.lo.help, p.hi.help].filter(Boolean).join(" ");
  }
  /** Takes both ends of a span out: one step; the table too once it is empty. */
  function resetPair(tablePath: Path, p: Pair) {
    const tbl = getAt(edits.doc, tablePath);
    if (!tbl || typeof tbl !== "object" || Array.isArray(tbl)) return;
    const next = { ...(tbl as Obj) };
    delete next[p.lo.key];
    delete next[p.hi.key];
    if (Object.keys(next).length === 0) edits.unset(tablePath, keep);
    else edits.set(tablePath, next as Json);
  }

  function numberOf(e: Event): number | undefined {
    const v = (e.currentTarget as HTMLInputElement).value;
    if (v.trim() === "") return undefined;
    const n = Number(v);
    return Number.isFinite(n) ? n : undefined;
  }

  function setJson(text: string) {
    const s = text.trim();
    if (s === "") {
      bad = false;
      put(undefined);
      return;
    }
    try {
      put(JSON.parse(s) as Json);
      bad = false;
    } catch {
      bad = true;
    }
  }

  /** A slider's range: the schema's, or the map's length or height for a key measured on it. */
  function rangeOf(f: Field): { lo: number; hi: number; step: number | "any"; at: number } | null {
    const axis = axisRange(parent, f.key, edits.length, edits.height);
    if (axis) {
      // Unset: where its default puts it; a far side (to, bottom) with none is the map's edge.
      const far = f.key === "to" || f.key === "bottom";
      return { lo: axis[0], hi: axis[1], step: 1, at: f.def ?? (far ? axis[1] : axis[0]) };
    }
    if (f.min === undefined || f.max === undefined) return null;
    return { lo: f.min, hi: f.max, step: f.kind === "integer" ? 1 : (f.max - f.min) / 100, at: f.def ?? (f.min <= 0 && f.max >= 0 ? 0 : f.min) };
  }

  // A variants field: which way it is written, and the label of each way.
  const way = $derived(field.kind === "variants" ? variantOf(field, value) : "");
  const chosen = $derived(way.startsWith("v:") ? (field.variants ?? [])[Number(way.slice(2))] : undefined);
  function choiceLabel(c: Json): string {
    return c === true ? t("modengine.maps_editor.yes") : c === false ? t("modengine.maps_editor.no") : String(c);
  }
  /** The empty choice of a list: its default by name where the help gives it. */
  const unsetLabel = (f: Field) => (f.defWord ? t("modengine.maps_editor.default_word", { value: f.defWord }) : t("modengine.maps_editor.default"));
  function wayLabel(v: Field): string {
    if (v.kind === "number" || v.kind === "integer") return t("modengine.maps_editor.way_number");
    if (v.kind === "string") return namesGroup ? t("modengine.maps_editor.way_group") : t("modengine.maps_editor.way_name");
    if (v.kind === "strings" || v.kind === "kinds") return t("modengine.maps_editor.way_list");
    if (v.kind === "object") {
      const keys = (v.fields ?? []).map((x) => x.key);
      if (keys.includes("average")) return t("modengine.maps_editor.way_range");
      if (keys.length === 2 && keys.includes("min") && keys.includes("max")) return t("modengine.maps_editor.way_min_max");
      if (keys.length === 1 && keys[0] === "face") return t("modengine.maps_editor.way_face");
      if (keys.includes("cross")) return t("modengine.maps_editor.way_shapes");
      return t("modengine.maps_editor.way_table", { keys: keys.join(", ") });
    }
    return v.example ? t("modengine.maps_editor.way_like", { example: v.example }) : "JSON";
  }
  function pickWay(w: string) {
    if (w === "") return put(undefined);
    if (w.startsWith("c:")) return put((field.choices ?? [])[Number(w.slice(2))]);
    const v = (field.variants ?? [])[Number(w.slice(2))];
    if (!v) return;
    let start = startOf(v, value);
    // A table naming a group starts with the first group, not an empty name.
    if (start && typeof start === "object" && !Array.isArray(start)) {
      for (const k of Object.keys(start)) if (start[k] === "" && GROUP_REFS.has(k) && groupNames[0]) start = { ...start, [k]: groupNames[0] };
    }
    if (start === "" && namesGroup && groupNames[0]) start = groupNames[0];
    put(start);
  }
</script>

<!-- One control for a value written as `f` takes it. -->
{#snippet control(f: Field, v: Json | undefined, name: string)}
  {#if f.kind === "number" || f.kind === "integer"}
    {@const r = rangeOf(f)}
    {#if r}
      <input type="range" disabled={locked} class:unset={typeof v !== "number"} min={r.lo} max={r.hi} step={r.step} value={typeof v === "number" ? v : r.at} aria-valuetext={unitOf(f) ? `${typeof v === "number" ? v : r.at} ${unitOf(f)}` : undefined} aria-label={name} aria-describedby={describe} oninput={(e) => {
        if (live) put(numberOf(e));
        else (e.currentTarget.nextElementSibling as HTMLInputElement).value = e.currentTarget.value;
      }} onchange={(e) => !live && put(numberOf(e))} />
    {/if}
    <input
      class="num"
      type="number"
      disabled={locked}
      min={f.min}
      max={f.max}
      step={f.kind === "integer" ? 1 : "any"}
      value={typeof v === "number" ? v : ""}
      placeholder={f.def !== undefined ? String(f.def) : t("modengine.maps_editor.default")}
      title={f.def !== undefined ? t("modengine.maps_editor.default_is", { value: f.def }) : undefined}
      aria-label={name} aria-describedby={describe} aria-required={field.required || undefined}
      onchange={(e) => put(numberOf(e))}
    />
    {#if unitOf(f)}<span class="unit" aria-hidden="true">{unitOf(f)}</span>{/if}
    {#if share !== null}<span class="unit" role="status">{t("modengine.maps_editor.share", { n: share })}</span>{/if}
    {#if lockable}
      <IconButton
        icon={locked ? IconLock : IconUnlock}
        label={locked ? t("modengine.maps_editor.height_unlock") : t("modengine.maps_editor.height_lock")}
        aria-pressed={locked}
        onclick={() => (edits.heightLocked = !edits.heightLocked)}
      />
    {/if}
  {:else if f.kind === "enum"}
    <select aria-label={name} aria-describedby={describe} aria-required={field.required || undefined} value={typeof v === "string" ? v : ""} onchange={(e) => put(e.currentTarget.value || undefined)}>
      <option value="">{f.required ? t("modengine.maps_editor.pick_one") : unsetLabel(f)}</option>
      {#each f.options ?? [] as o (o)}<option value={o}>{o}</option>{/each}
    </select>
  {:else if f.kind === "bool"}
    <select
      aria-label={name} aria-describedby={describe} aria-required={field.required || undefined}
      value={v === true ? "yes" : v === false ? "no" : ""}
      onchange={(e) => {
        const s = e.currentTarget.value;
        put(s === "yes" ? true : s === "no" ? false : undefined);
      }}
    >
      <option value="">{t("modengine.maps_editor.default")}</option>
      <option value="yes">{t("modengine.maps_editor.yes")}</option>
      <option value="no">{t("modengine.maps_editor.no")}</option>
    </select>
  {:else if f.kind === "string" && placementNames}
    <select aria-label={name} aria-describedby={describe} value={typeof v === "string" ? v : ""} onchange={(e) => put(e.currentTarget.value || undefined)}>
      <option value="">{placementNames.length > 0 ? t("modengine.maps_editor.pick_one") : t("modengine.maps_editor.link_none")}</option>
      {#each placementNames as g (g)}<option value={g}>{g}</option>{/each}
      {#if typeof v === "string" && v !== "" && !placementNames.includes(v)}<option value={v}>{v}</option>{/if}
    </select>
  {:else if f.kind === "string" && namesGroup}
    <select aria-label={name} aria-describedby={describe} aria-required={field.required || undefined} value={typeof v === "string" ? v : ""} onchange={(e) => put(e.currentTarget.value || undefined)}>
      <option value="">{t("modengine.maps_editor.default")}</option>
      {#each groupNames as g (g)}<option value={g}>{g}</option>{/each}
      {#if typeof v === "string" && v !== "" && !groupNames.includes(v)}<option value={v}>{v}</option>{/if}
    </select>
  {:else if f.kind === "string"}
    <input type="text" aria-label={name} aria-describedby={describe} aria-required={field.required || undefined} value={typeof v === "string" ? v : ""} placeholder={t("modengine.maps_editor.default")} onchange={(e) => put(e.currentTarget.value || undefined)} />
  {:else if f.kind === "strings"}
    <input
      type="text"
      aria-label={name} aria-describedby={describe} aria-required={field.required || undefined}
      value={Array.isArray(v) ? listText(v.map(String)) : ""}
      placeholder={t("modengine.maps_editor.comma_list")}
      onchange={(e) => {
        const parts = listOf(e.currentTarget.value);
        put(parts.length > 0 ? parts : undefined);
      }}
    />
  {:else if f.kind === "kinds"}
    {@const list = Array.isArray(v) ? v : []}
    <div class="kinds" role="group" aria-label={name} aria-describedby={describe}>
      {#each f.options ?? [] as o (o)}
        <label class="kind">
          <input
            type="checkbox"
            checked={list.includes(o)}
            onchange={(e) => {
              const next = e.currentTarget.checked ? [...list, o] : list.filter((x) => x !== o);
              put(next);
            }}
          />
          {o}
        </label>
      {/each}
    </div>
  {:else if f.kind === "numbers" || f.kind === "points"}
    <NumberList kind={f.kind} value={v} size={f.size} {name} describedby={describe} onchange={put} />
  {:else if f.kind === "free"}
    <FreeValue value={v} {name} describedby={describe} onchange={put} />
  {:else}
    <textarea
      class="json"
      class:bad
      spellcheck="false"
      aria-label={name} aria-describedby={describe} aria-required={field.required || undefined}
      aria-invalid={bad}
      value={v === undefined ? "" : JSON.stringify(v)}
      placeholder={f.example ? t("modengine.maps_editor.json_example", { example: f.example }) : t("modengine.maps_editor.json_hint")}
      onchange={(e) => setJson(e.currentTarget.value)}
    ></textarea>
  {/if}
{/snippet}

{#snippet help()}
  {#if field.help}
    <div class="help-row">
      <p class="help" class:open={helpOpen} id={helpId} bind:this={helpEl}>{field.help}</p>
      {#if clamped || helpOpen}
        <button
          type="button"
          class="more"
          aria-label={t(helpOpen ? "modengine.maps_editor.help_less_label" : "modengine.maps_editor.help_more_label", { key: label })}
          aria-expanded={helpOpen}
          aria-controls={helpId}
          onclick={() => (helpOpen = !helpOpen)}
        >
          {helpOpen ? t("modengine.maps_editor.help_less") : t("modengine.maps_editor.help_more")}
        </button>
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet reset()}
  <span class="reset">
    {#if isSet && !locked}<IconButton icon={IconClose} label={t("modengine.maps_editor.reset_key", { key: field.key })} onclick={() => put(undefined)} />{/if}
  </span>
{/snippet}

{#snippet name()}
  <span class="key" title={field.key}>
    {labelOf(field.key)}{#if field.required}<abbr class="need" title={t("modengine.maps_editor.needed")}>*</abbr>{/if}
  </span>
{/snippet}

<!-- A table's keys: a span's two ends (from and to) as one row, the rest each a field. -->
{#snippet subfields(fields: Field[], tablePath: Path, on: string, within: string)}
  {#each layoutOf(fields) as row (row.field?.key)}
    {#if row.pair}
      {@const p = row.pair}
      {@const tbl = getAt(edits.doc, tablePath)}
      {@const pairSet = !!tbl && typeof tbl === "object" && !Array.isArray(tbl) && ((tbl as Obj)[p.lo.key] !== undefined || (tbl as Obj)[p.hi.key] !== undefined)}
      {@const hid = `${uid}-${p.lo.key}-help`}
      <div class="field" class:set={pairSet}>
        <span class="key" title={`${p.lo.key}, ${p.hi.key}`}>{t(PAIR_LABELS[p.lo.key] ?? "modengine.maps_editor.pair_min_max")}</span>
        <div class="control"><RangePair pair={p} path={tablePath} parent={on} {within} {keep} describedby={hid} row={PAIR_LABELS[p.lo.key] && p.lo.key !== "min" ? t(PAIR_LABELS[p.lo.key]) : ""} /></div>
        <span class="reset">
          {#if pairSet}<IconButton icon={IconClose} label={t("modengine.maps_editor.reset_pair", { lo: p.lo.key, hi: p.hi.key })} onclick={() => resetPair(tablePath, p)} />{/if}
        </span>
        <div class="help-row"><p class="help open" id={hid}>{pairHelp(p, on)}</p></div>
      </div>
    {:else if row.field}
      <SchemaField field={row.field} path={tablePath} {keep} parent={on} {within} />
    {/if}
  {/each}
{/snippet}

{#if table}
  {@render subfields(table.fields, table.path, table.on, table.within)}
{:else if field.kind === "list" || field.kind === "map"}
  <!-- A list of tables, or names to values: their editor under the whole row. -->
  <fieldset class="object" class:set={isSet} aria-describedby={field.help ? helpId : undefined}>
    <legend class="field head">
      {@render name()}
      <span class="control"></span>
      {@render reset()}
    </legend>
    <div class="ohelp">{@render help()}</div>
    {#if field.kind === "list"}
      <ListField {field} {at} {label} {keep} />
    {:else}
      <MapField {field} {at} {label} {keep} />
    {/if}
  </fieldset>
{:else if field.kind === "object" && lone}
  <!-- A table that is only a span: one row, its ends side by side. -->
  <div class="field" class:set={isSet}>
    {@render name()}
    <div class="control"><RangePair pair={lone} path={at} parent={field.key} within={label} {keep} describedby={field.help ? helpId : undefined} /></div>
    {@render reset()}
    {@render help()}
  </div>
{:else if field.kind === "object"}
  <fieldset class="object" class:set={isSet} aria-describedby={field.help ? helpId : undefined}>
    <legend class="field head">
      {@render name()}
      <span class="control"></span>
      {@render reset()}
    </legend>
    <div class="ohelp">{@render help()}</div>
    {#if box}<BoxDiagram {...box} length={edits.length} height={edits.height} />{/if}
    {#if missing.length > 0}<p class="error" role="alert">{t("modengine.maps_editor.needs", { keys: missing.join(", ") })}</p>{/if}
    {@render subfields(shownFields(field, value), at, field.key, label)}
  </fieldset>
{:else}
  <div class="field" class:set={isSet}>
    {@render name()}
    <div class="control">
      {#if field.kind === "variants"}
        <select class="way" aria-label={t("modengine.maps_editor.way_of", { key: label.toLowerCase() })} aria-describedby={field.help ? helpId : undefined} value={way} onchange={(e) => pickWay(e.currentTarget.value)}>
          <option value="">{unsetLabel(field)}</option>
          {#each field.choices ?? [] as c, i (i)}<option value={`c:${i}`}>{choiceLabel(c)}</option>{/each}
          {#each field.variants ?? [] as v, i (i)}<option value={`v:${i}`}>{wayLabel(v)}</option>{/each}
          {#if isSet && way === ""}<option value="" disabled>{t("modengine.maps_editor.way_unknown")}</option>{/if}
        </select>
        {#if chosen && chosen.kind !== "object"}{@render control(chosen, value, label)}{/if}
      {:else}
        {@render control(field, value, label)}
      {/if}
    </div>
    {@render reset()}
    {#if bad}<span class="error" role="alert">{t("modengine.maps_editor.not_json", { key: field.key, example: field.example ?? "{}" })}</span>{/if}
    {#if isSet && overruled}<span class="error warn" role="status">{t("modengine.maps_editor.gives_way", { key: overruled })}</span>{/if}
    {#if isSet && field.kind === "variants" && way === ""}<span class="error" role="alert">{t("modengine.maps_editor.way_bad", { value: JSON.stringify(value) })}</span>{/if}
    {@render help()}
    {#if chosen?.kind === "object"}
      <div class="sub">
        {#if missingOf(chosen, value).length > 0}<p class="error" role="alert">{t("modengine.maps_editor.needs", { keys: missingOf(chosen, value).join(", ") })}</p>{/if}
        {@render subfields(chosen.fields ?? [], at, field.key, label)}
      </div>
    {/if}
  </div>
{/if}

<style>
  .field {
    display: grid;
    /* The last column fits the reset button, there or not, so rows line up. */
    grid-template-columns: minmax(calc(var(--qm-text-13) * 6.8), calc(var(--qm-text-13) * 9.8)) minmax(0, 1fr) 28px;
    align-items: center;
    gap: 2px var(--qm-space-2);
    padding: 6px 0;
  }

  .field + .field {
    border-top: 1px solid color-mix(in srgb, var(--qm-border) 55%, transparent);
  }

  .key {
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    line-height: 1.25;
    overflow-wrap: anywhere;
  }

  .set > .key,
  .set > .head > .key {
    color: var(--qm-text);
    font-weight: 600;
  }

  .need {
    margin-left: 2px;
    color: var(--qm-danger);
    text-decoration: none;
  }

  .control {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    min-width: 0;
  }

  .control > * {
    flex: 1;
    min-width: 0;
  }

  .control .num {
    flex: 0 0 calc(var(--qm-text-13) * 6.8);
  }

  .control .unit {
    flex: none;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .control .way {
    flex: 1 1 calc(var(--qm-text-13) * 9.8);
  }

  .control .way + * {
    flex: 1 1 auto;
  }

  .control .way + .num {
    flex: 0 0 calc(var(--qm-text-13) * 6.8);
  }

  .control input[type="range"] {
    accent-color: var(--qm-accent);
  }

  /* Unset: it rests at the default, grey where a value set is in the accent. */
  .control input[type="range"].unset {
    accent-color: var(--qm-text-muted);
  }

  .kinds {
    display: flex;
    flex-wrap: wrap;
    gap: 2px var(--qm-space-3);
    font-size: var(--qm-text-12);
  }

  .kind {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  /* Grows with what it holds; the panel's scrollbar is the only one. */
  .json {
    width: 100%;
    field-sizing: content;
    overflow-y: hidden;
    resize: none;
    font-family: var(--qm-font-mono);
  }

  .json.bad {
    border-color: var(--qm-danger);
  }

  .reset {
    display: flex;
    justify-content: center;
  }

  /* Help and messages run under the whole row: the label column is too narrow to hold them. */
  .help-row,
  .error {
    grid-column: 1 / -1;
  }

  .help-row {
    display: flex;
    align-items: flex-end;
    gap: var(--qm-space-2);
  }

  .help {
    display: -webkit-box;
    flex: 1;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    line-height: 1.35;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .help.open {
    display: block;
  }

  .more {
    flex: none;
    min-height: 24px;
    padding: 0 2px;
    border: none;
    border-radius: var(--qm-radius-sm);
    background: none;
    color: var(--qm-accent-text);
    font-size: var(--qm-text-12);
    text-decoration: underline;
  }

  .error {
    margin: 0;
    color: var(--qm-danger);
    font-size: var(--qm-text-12);
  }

  .error.warn {
    color: var(--qm-warn);
  }

  .sub {
    grid-column: 1 / -1;
    padding-left: var(--qm-space-2);
    border-left: 2px solid var(--qm-accent);
  }

  .object {
    margin: var(--qm-space-1) 0;
    padding: 0 0 var(--qm-space-1) var(--qm-space-3);
    border: none;
    border-left: 2px solid var(--qm-border);
  }

  .object.set {
    border-left-color: var(--qm-accent);
  }

  .ohelp {
    display: grid;
    padding-bottom: var(--qm-space-1);
  }

  .object > .error {
    display: block;
    padding-bottom: var(--qm-space-1);
  }

  /* A narrow panel: each label over its control, which gets the whole width. */
  @container props (max-width: 360px) {
    .field:not(.head) {
      grid-template-columns: minmax(0, 1fr) 28px;
    }

    .field:not(.head) > .key {
      grid-column: 1 / -1;
    }
  }

  legend.head {
    width: 100%;
    padding: 6px 0 2px;
  }
</style>
