<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import type { Attachment } from "svelte/attachments";
  import type { Action } from "svelte/action";
  import { dndzone, type DndEvent, type DndZoneAttributes, type Options } from "svelte-dnd-action";
  import { IconChevronDown, IconGrip, IconLock } from "../../../components/icons";
  import { Button, Callout, Checkbox, Dialog, IconButton, Skeleton } from "../../../components/ui";
  import { call, errorText } from "../../../lib/api";
  import { commands, type InferredEdge, type OrderRule, type PatchDetail, type PatchExecutionRecord, type PreviewResult } from "../../../lib/bindings";
  import { edgeText } from "../../../lib/patches/groups";
  import { authorEdges, crossedEdges, moved, moveToRule, type AuthorEdge, type OrderItem } from "../../../lib/patches/order";
  import { recordState } from "../../../lib/patches/state";
  import ImpactNotes from "./ImpactNotes.svelte";
  import OrderCompare from "./OrderCompare.svelte";
  import PatchRow from "./PatchRow.svelte";

  interface Props {
    file: string;
    /** The file's patches and what they did (any order; the view sorts by the engine's order). */
    records: PatchExecutionRecord[];
    modNames: Record<string, string>;
    canMutate: boolean;
    /** Anchors on another patch's code in this file. */
    edges?: InferredEdge[];
    selected?: string | null;
    onselect: (patchId: string) => void;
  }

  let { file, records, modNames, canMutate, edges: inferred = [], selected = null, onselect }: Props = $props();

  type Row = { id: string; d: PatchDetail; item: OrderItem };

  let rows = $state<Row[] | null>(null);
  let dragItems = $state<Row[] | null>(null);
  let armed = $state(false);
  type Preview = { status: "loading" } | { status: "ready"; data: PreviewResult } | { status: "error"; message: string };
  /** A move waiting for Apply: every order change is previewed first. */
  let pending = $state<{ rule: OrderRule; now: OrderItem[]; after: OrderItem[]; crossed: AuthorEdge[]; preview: Preview } | null>(null);
  let confirmOpen = $state(false);
  /** "I understand" for an order that runs a mod before one it depends on (D39). */
  let understood = $state(false);
  let busy = $state(false);
  let seq = 0;
  let previewSeq = 0;

  const mod = (id: string) => modNames[id] ?? id;
  const list = $derived(rows ?? []);
  const items = $derived(list.map((r) => r.item));
  const edges = $derived(authorEdges(items));
  const nameOf = (id: string) => list.find((r) => r.id === id)?.item.name ?? id;
  const recordOf = (id: string) => records.find((r) => r.patch_id === id);

  async function load() {
    const mine = ++seq;
    const ds = await Promise.all(
      records.map((r) => call(commands.patchDetail(r.patch_id), { expect: ["not_found", "conflict"] }).catch(() => undefined)),
    );
    if (mine !== seq) return;
    const at = (d: PatchDetail) => d.positions.find((p) => p.target_file === file)?.index ?? Number.MAX_SAFE_INTEGER;
    rows = ds
      .filter((d): d is PatchDetail => d !== undefined)
      .sort((a, b) => at(a) - at(b))
      .map((d) => ({
        id: d.patch_id,
        d,
        item: { id: d.patch_id, mod: d.mod_id, name: qm(d.name) ?? d.patch_id, priority: d.priority, before: d.declared_before, after: d.declared_after },
      }));
  }

  $effect(() => {
    void file;
    void records;
    void load();
  });

  async function preview(rule: OrderRule) {
    const mine = ++previewSeq;
    if (pending) pending.preview = { status: "loading" };
    try {
      const data = await call(commands.simulationPreview({ order_rules: [rule], focus_file: file }), { expect: ["cancelled", "conflict"] });
      if (mine === previewSeq && pending) pending.preview = { status: "ready", data };
    } catch (e) {
      if (mine === previewSeq && pending) pending.preview = { status: "error", message: errorText(e) };
    }
  }

  function move(from: number, to: number) {
    const rule = moveToRule(items, from, to);
    if (!rule || !canMutate) return;
    pending = { rule, now: items, after: moved(items, from, to), crossed: crossedEdges(items, from, to), preview: { status: "loading" } };
    understood = false;
    confirmOpen = true;
    void preview(rule);
  }

  async function apply() {
    if (!pending || busy) return;
    busy = true;
    try {
      await call(commands.patchOrderSet(pending.rule));
      confirmOpen = false;
    } catch {
      // call() showed the error.
    } finally {
      busy = false;
    }
  }

  function onkeydown(e: KeyboardEvent, i: number) {
    if (!e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
    e.preventDefault();
    move(i, e.key === "ArrowUp" ? i - 1 : i + 1);
  }

  const options = $derived<Options<Row>>({
    items: dragItems ?? list,
    flipDurationMs: 0,
    dragDisabled: !armed || !canMutate,
    zoneTabIndex: -1,
    zoneItemTabIndex: 0,
    autoAriaDisabled: true,
    dropTargetStyle: {},
    type: `qm-patch-order:${file}`,
  });

  let zoneApi: { update: (o: Options<Row>) => void } | null = null;
  const zone: Action<HTMLElement, Options<Row>, DndZoneAttributes<Row>> = (node, opts) => {
    const z = dndzone(node, opts) as { update: (o: Options<Row>) => void; destroy: () => void };
    zoneApi = z;
    return { update: (o) => z.update(o), destroy: () => z.destroy() };
  };

  // Pointer drag only from the handle, like the mod list; Alt+Up/Down is the keyboard path.
  const handle: Attachment<HTMLElement> = (el) => {
    const arm = () => {
      if (!canMutate) return;
      armed = true;
      zoneApi?.update({ ...options, dragDisabled: false });
      window.addEventListener("mouseup", () => (armed = false), { once: true });
    };
    el.addEventListener("mousedown", arm);
    return () => el.removeEventListener("mousedown", arm);
  };

  function onfinalize(e: CustomEvent<DndEvent<Row>>) {
    const id = e.detail.info.id;
    const from = list.findIndex((r) => r.id === id);
    const to = e.detail.items.findIndex((r) => r.id === id);
    dragItems = null;
    armed = false;
    if (from !== -1 && to !== -1) move(from, to);
  }

  /** The patches whose code `id` uses, or that use its code. */
  function usesText(id: string): string[] {
    const known = (x: string) => list.some((r) => r.id === x);
    return [...new Set(inferred.filter((e) => e.patch_id === id && known(e.uses_patch_id)).map((e) => edgeText(nameOf(id), nameOf(e.uses_patch_id))))];
  }

  function lockText(id: string): string[] {
    return edges.flatMap((e) =>
      e.then === id ? [t("mods.order_view.must_after", { name: nameOf(e.first), mod: mod(e.setBy) })] :
      e.first === id ? [t("mods.order_view.must_before", { name: nameOf(e.then), mod: mod(e.setBy) })] : [],
    );
  }
</script>

<div class="order-view">
  {#if rows === null}
    <div class="loading" aria-busy="true" aria-label={t("mods.order_view.loading_the_order")}><Skeleton lines={4} /></div>
  {:else}
    <ol
      class="rows"
      aria-label={t("mods.order_view.order_in", { file })}
      use:zone={options}
      onconsider={(e) => (dragItems = e.detail.items)}
      {onfinalize}
    >
      {#each dragItems ?? list as r, i (r.id)}
        {@const rec = recordOf(r.id)}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
        <li class="row" tabindex="0" onkeydown={(e) => onkeydown(e, i)}>
          <PatchRow
            n={i + 1}
            id={r.id}
            name={r.item.name}
            modId={r.item.mod}
            modName={mod(r.item.mod)}
            state={r.d.disabled ? "disabled" : rec ? recordState(rec) : null}
            {canMutate}
            selected={r.id === selected}
            onpick={() => onselect(r.id)}
          >
            {#snippet start()}<span class="handle" aria-hidden="true" {@attach handle}><IconGrip /></span>{/snippet}
            {#snippet note()}
              {#if r.d.profile_rules.some((x) => x.patch === r.id)}
                <span class="yours">
                  {t("mods.order_view.moved_by_you")}
                  <button type="button" class="qm-link" disabled={!canMutate} onclick={() => call(commands.patchOrderReset(r.id)).catch(() => {})}>{t("common.reset")}</button>
                </span>
              {/if}
              {#each lockText(r.id) as text (text)}<span class="lock"><IconLock />{text}</span>{/each}
              {#each usesText(r.id) as text (text)}<span>{text}</span>{/each}
              <span>{t("mods.order_view.priority", { n: r.item.priority })}</span>
            {/snippet}
            {#snippet end()}
              <IconButton class="up" icon={IconChevronDown} label={t("mods.order_view.move_up", { name: r.item.name })} disabled={!canMutate || i === 0} onclick={() => move(i, i - 1)} />
              <IconButton icon={IconChevronDown} label={t("mods.order_view.move_down", { name: r.item.name })} disabled={!canMutate || i === list.length - 1} onclick={() => move(i, i + 1)} />
            {/snippet}
          </PatchRow>
        </li>
      {/each}
    </ol>
  {/if}
</div>

{#if pending}
  {@const p = pending}
  {@const crossed = p.crossed.length > 0}
  {@const breaks = p.preview.status === "ready" && p.preview.data.impact.breaks_file}
  {@const warnings = p.preview.status === "ready" ? (p.preview.data.impact.relation_warnings ?? []) : []}
  <Dialog
    bind:open={confirmOpen}
    title={crossed ? t("mods.order_view.override_title", { mod: mod(p.crossed[0].setBy) }) : t("mods.order_view.move_title", { name: nameOf(p.rule.patch) })}
    description={crossed
      ? p.crossed.map((e) => t("mods.order_view.must_run_after", { name: nameOf(e.then), other: nameOf(e.first) })).join(" ") + " " + t("mods.order_view.author_set")
      : p.rule.before?.length
        ? t("mods.order_view.will_run_before", { name: nameOf(p.rule.patch), others: p.rule.before.map(nameOf).join(", "), file })
        : t("mods.order_view.will_run_after", { name: nameOf(p.rule.patch), others: (p.rule.after ?? []).map(nameOf).join(", "), file })}
    initialFocus="content"
    size="lg"
    dismissible={!busy}
  >
    <OrderCompare now={p.now} after={p.after} id={p.rule.patch} modName={mod} />
    {#if p.preview.status === "loading"}
      <div aria-busy="true" aria-label={t("mods.order_view.checking_what_changes")}><Skeleton lines={3} /></div>
    {:else if p.preview.status === "error"}
      <Callout tone="danger" title={t("mods.order_view.could_not_check_what_this")}>
        {qm(p.preview.message)}
        {#snippet action()}<Button size="sm" onclick={() => preview(p.rule)}>{t("common.retry")}</Button>{/snippet}
      </Callout>
    {:else}
      <ImpactNotes impact={p.preview.data.impact} {modNames} name={nameOf} />
      {#if warnings.length > 0}
        <Callout tone="warn" title={t("mods.order_view.this_order_may_break_a")}>
          <ul class="warnings">
            {#each warnings as w (w.rule + w.text)}<li>{qm(w.text)}.</li>{/each}
          </ul>
          {#snippet action()}<Checkbox label={t("mods.order_view.i_understand")} bind:checked={understood} disabled={busy} />{/snippet}
        </Callout>
      {/if}
    {/if}
    {#snippet footer()}
      <Button variant={crossed ? "primary" : "secondary"} disabled={busy} onclick={() => (confirmOpen = false)}>{t("common.cancel")}</Button>
      <Button
        variant={crossed ? "danger" : "primary"}
        disabled={busy || p.preview.status !== "ready" || breaks || (warnings.length > 0 && !understood)}
        aria-busy={busy}
        onclick={apply}
      >
        {crossed ? t("mods.order_view.override") : t("mods.order_view.move")}
      </Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .loading {
    padding: var(--qm-space-3) var(--qm-space-4);
  }

  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .row:focus-visible {
    outline: none;
    box-shadow: inset var(--qm-focus-ring);
  }

  .handle {
    display: inline-flex;
    color: var(--qm-text-muted);
    cursor: grab;
  }

  .row :global(.up svg) {
    transform: rotate(180deg);
  }

  .yours {
    color: var(--qm-text);
  }

  .lock {
    display: inline-flex;
    align-items: center;
    gap: var(--qm-space-1);
  }

  .lock :global(svg) {
    flex: none;
    width: 12px;
    height: 12px;
  }

  .warnings {
    margin: 0;
    padding: 0 0 0 var(--qm-space-4);
  }
</style>
