<script lang="ts">
  // What the mod adds to the game or changes in it, wherever it is written: one row for a thing,
  // however many files and tables it has.
  import { qm, t } from "../../lib/i18n.svelte";
  import { tick, untrack } from "svelte";
  import { call } from "../../lib/api";
  import { commands, type ThingKind } from "../../lib/bindings";
  import { IconChevronDown, IconChevronRight, IconDanger, IconFile, IconMore, IconPlus, IconReset, IconTable, IconWarn } from "../../components/icons";
  import { Button, ConfirmDialog, IconButton, LazyRows, Menu, type MenuItem } from "../../components/ui";
  import { GAME_KIND, GROUPS, isFile, isTable, isWhole, linesOf, troubleOf, words, type Row } from "../../lib/engine/things";
  import { filesOf, hasThings, thingsOf } from "../../lib/engine/plugins";
  import { TABLE_KINDS } from "../../lib/engine/table";
  import { engine } from "../../lib/stores/engine.svelte";
  import { tryCode } from "../../lib/engine/live";
  import { layout } from "../../lib/stores/layout.svelte";
  import { live } from "../../lib/stores/live.svelte";
  import { factionPlace } from "../../lib/engine/inspect";
  import { routeOf } from "../../lib/engine/newthing";
  import { detailOf, kindLabel, outline } from "../../lib/stores/outline.svelte";
  import { plugins } from "../../lib/stores/plugins.svelte";
  import { profiles } from "../../lib/stores/profiles.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";
  import NameDialog from "../profiles/NameDialog.svelte";
  import KindIcon from "./KindIcon.svelte";

  interface Props {
    /** Opens the New dialog at a kind. */
    onnew: (kind: ThingKind, like?: boolean) => void;
    /** Shows a file in the Files tab. */
    onfile: (path: string) => void;
    /** A thing is opened, not only picked: its values are wanted in front. */
    onopen: () => void;
    /** Asks before a plugin is turned on. */
    onplugin: (id: string) => void;
  }

  let { onnew, onfile, onopen, onplugin }: Props = $props();

  let filter = $state("");
  /** Groups folded, or with the game's things opened, by hand. */
  let folded = $state<Partial<Record<ThingKind, boolean>>>({});
  let menuFor = $state<{ row: Row; at: DOMRect } | { kind: ThingKind; at: DOMRect } | null>(null);
  let naming = $state<{ row: Row; copy: boolean } | null>(null);
  let deleting = $state<Row | null>(null);
  let box = $state<HTMLElement | null>(null);

  const q = $derived(filter.trim().toLowerCase());
  const matches = (r: Row) => !q || r.label.toLowerCase().includes(q) || r.id.toLowerCase().includes(q) || (r.replaces ?? "").toLowerCase().includes(q);

  /** Files that are part of a plugin's things are listed there, not a second time by themselves. */
  const inTheirs = $derived(plugins.on.flatMap((p) => p.kinds.flatMap((k) => filesOf(k, engine.tree))));
  const listedBelow = (r: Row) => r.things.length > 0 && r.things.every((x) => isWhole(x) && inTheirs.some((f) => (f.endsWith("/") ? x.file.startsWith(f) : x.file === f)));

  const groups = $derived(
    GROUPS.map(([kind]) => {
      const mine = (outline.mine.get(kind) ?? []).filter((r) => !listedBelow(r));
      const listed = outline.withGame && GAME_KIND[kind] !== undefined;
      // The game's lists run to hundreds: folded until opened, or while something is looked for.
      const open = q !== "" ? true : (folded[kind] ?? (listed && mine.length === 0)) === false;
      const rows = open ? outline.rows(kind).filter((r) => matches(r) && !listedBelow(r)) : [];
      return { kind, mine: mine.length, listed, open, rows };
    }).filter((g) => (q ? g.rows.length > 0 : g.mine > 0 || g.listed)),
  );

  // What the plugins that are on work on, one group for each of their kinds.
  const theirs = $derived(
    plugins.on.flatMap((p) =>
      p.kinds.map((k) => {
        const all = thingsOf(k, engine.tree);
        return { plugin: p.id, kind: k, count: all.length, rows: all.filter((x) => !q || x.id.toLowerCase().includes(q)) };
      }),
    ).filter((g) => (q ? g.rows.length > 0 : g.count > 0 || g.kind.new)),
  );
  /** Plugins that are off, though the mod has things for them. */
  const idle = $derived(plugins.list.filter((p) => !p.on && !p.problem && hasThings(p, engine.tree)));
  let closed = $state<Record<string, boolean>>({});

  $effect(() => {
    void engine.folder;
    filter = "";
  });

  // The names the game's things go by, and all of them while they are listed.
  $effect(() => {
    const kinds = outline.withGame ? GROUPS.map((g) => g[0]) : [...outline.mine.keys()];
    untrack(() => kinds.forEach((k) => void outline.readGame(k)));
  });

  const off = $derived(new Set(profiles.active?.disabled_patches ?? []));
  const patchIds = (r: Row) => {
    const mod = engine.testPlan?.mod_id ?? "";
    return [r.id, r.id.includes(":") ? r.id : `${mod}:${r.id}`];
  };
  const isOff = (r: Row) => r.group === "patch" && patchIds(r).some((id) => off.has(id));

  /** What a row says beside its name: what it stands in for, belongs to or starts from. */
  function detail(r: Row): string {
    return isOff(r) ? t("modengine.outline.off_in", { profile: profiles.activeSummary?.name ?? "" }) : detailOf(r);
  }

  // The keys go along to what is picked elsewhere, such as a thing just made, not only the mark.
  $effect(() => {
    const key = outline.picked;
    // Its row may only come with the next reading.
    void outline.rev;
    const timer = setTimeout(() => {
      const at = document.activeElement;
      if (at instanceof HTMLElement && box?.contains(at) && at.dataset.row && at.dataset.row !== key) box.querySelector<HTMLElement>('[data-row][aria-current="true"]')?.focus();
    }, 60);
    return () => clearTimeout(timer);
  });

  // With the filter gone the list is long again: back to the row that is picked.
  let filtered = false;
  $effect(() => {
    if (filtered && q === "") void tick().then(() => box?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: "center" }));
    filtered = q !== "";
  });

  const more = $derived(new Map((outline.data?.code ?? []).filter((c) => c.unnamed > 0).map((c) => [c.file, c.unnamed])));

  function menu(e: MouseEvent, row: Row) {
    e.preventDefault();
    const at = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menuFor = { row, at: e.type === "contextmenu" ? new DOMRect(e.clientX, e.clientY, 0, 0) : at };
  }

  async function setOff(r: Row, on: boolean) {
    await call(commands.patchSetEnabled(patchIds(r)[1], on)).catch(() => {});
    await profiles.load().catch(() => {});
  }

  async function named(name: string) {
    const n = naming;
    if (!n) return;
    const to = name.trim();
    if (!n.copy) {
      const folder = engine.folder;
      if (!folder || to === n.row.id) return;
      const got = await call(commands.engineRenameThing(folder, engine.unsaved, n.row.things[0].kind, n.row.id, to), { expect: ["invalid_input", "conflict"] });
      await engine.put(got.texts);
      outline.picked = `${n.row.group}:${to}`;
      if (got.code.length > 0) toasts.info(t("modengine.outline.renamed_look", { files: got.code.join(", "), id: n.row.id }));
      return;
    }
    const x = n.row.things.find((y) => y.key.length > 0);
    if (!x) return;
    if ((outline.mine.get(n.row.group) ?? []).some((r) => r.id === to)) {
      throw new Error(t("modengine.new.taken"));
    }
    if (/[\s"'[\]{}]/.test(to)) throw new Error(t("modengine.outline.bad_id"));
    const last = x.key[x.key.length - 1];
    const parent = x.key.slice(0, -1);
    await engine.setFields(
      x.file,
      async (text) => {
        const [list, own] = await Promise.all([call(commands.engineFieldValues(text, parent)), call(commands.engineFieldValues(text, x.key))]);
        // An entry of a list says which it is by a key; a named table by its name alone.
        const idKey = typeof last === "number" ? ["tag", "id", "name", "slot"].find((k) => (own as Record<string, unknown>)[k] === n.row.id) : undefined;
        const values = Object.entries(own as Record<string, never>).filter(([k]) => k !== idKey);
        return {
          key: [...parent, typeof last === "number" ? (list as unknown[]).length : to],
          first: [...(idKey ? [{ key: [idKey], value: to }] : []), ...values.map(([k, value]) => ({ key: [k], value }))],
        };
      },
      [],
    );
    outline.picked = `${n.row.group}:${to}`;
  }

  const items = $derived(menuFor ? ("row" in menuFor ? actions(menuFor.row) : groupActions(menuFor.kind)) : []);

  /** A new thing of the kind can start from one there is. */
  const startsFrom = (k: ThingKind) => routeOf(k, outline.data ? factionPlace(outline.data, null) : null)?.fields.some((f) => f.key === "based_on" || f.key === "of") ?? false;

  function actions(r: Row): (MenuItem & { onselect: () => void })[] {
    const has = r.things.length > 0;
    const table = isTable(r);
    const at = linesOf(r);
    const own = has && !r.replaces && r.id !== "" && table;
    return [
      { label: t("common.open"), onselect: () => void outline.show(r).catch(() => {}) },
      { label: t("modengine.outline.go_to_lines"), disabled: !at, onselect: () => (outline.pick(r), void outline.lines(r).catch(() => {})) },
      ...(live.ready && tryCode(r) ? [{ label: t("modengine.live.try"), shortcut: "Ctrl+Enter", onselect: () => tryOut(r) }] : []),
      { label: t("modengine.outline.show_in_files"), disabled: !has, onselect: () => onfile(r.things[0].file) },
      { label: t("modengine.outline.rename_id"), shortcut: "F2", separatorBefore: true, disabled: !own || r.group === "patch", disabledReason: r.replaces ? t("modengine.outline.games_id") : undefined, onselect: () => (naming = { row: r, copy: false }) },
      own || !startsFrom(r.group)
        ? { label: t("modengine.outline.duplicate"), disabled: !own, onselect: () => (naming = { row: r, copy: true }) }
        : { label: t("modengine.outline.new_like"), onselect: () => (outline.pick(r), onnew(r.group, true)) },
      { label: t("modengine.outline.copy_values"), shortcut: "Ctrl+C", disabled: !TABLE_KINDS.includes(r.group), onselect: () => void copyValues(r) },
      { label: outline.copied && outline.fits(r) ? t("modengine.outline.paste_values_of", { name: outline.copied.of }) : t("modengine.outline.paste_values"), shortcut: "Ctrl+V", disabled: !outline.fits(r), onselect: () => void outline.pasteValues([r]).then(() => outline.pick(r)).catch(() => {}) },
      { label: t("modengine.outline.copy_id"), disabled: r.id === "", onselect: () => void navigator.clipboard.writeText(r.id) },
      ...(r.group === "patch" && r.things[0]?.patch ? [{ label: t("modengine.outline.off_for_testing"), checked: isOff(r), separatorBefore: true, onselect: () => void setOff(r, isOff(r)) }] : []),
      {
        label: r.replaces && table ? t("modengine.outline.put_back") : t("common.delete"),
        shortcut: "Del",
        danger: true,
        separatorBefore: true,
        disabled: !has || (!table && !isFile(r)) || r.group === "mod",
        disabledReason: has && r.things[0].by_code ? t("modengine.outline.by_code_reason") : undefined,
        onselect: () => (deleting = r),
      },
    ];
  }

  /** Brings the thing into the battle of the test that runs; what came of it is in the console. */
  function tryOut(r: Row) {
    const code = tryCode(r);
    if (!code) return;
    void live.run(code).then((l) => l && (l.ok ? toasts.info(t("modengine.live.done", { code })) : toasts.error(l.text)));
  }

  async function copyValues(r: Row) {
    await outline.copyValues(r).catch(() => {});
    toasts.info(outline.copied?.parts.length ? t("modengine.outline.values_copied", { name: r.label }) : t("modengine.outline.no_values_set", { name: r.label }));
  }

  function groupActions(kind: ThingKind): MenuItem[] {
    const all = (open: boolean) => () => (folded = Object.fromEntries(GROUPS.map(([k]) => [k, !open])));
    return [
      ...(kind === "mod" ? [] : [{ label: t("modengine.outline.new_in", { kind: kindLabel(kind) }), onselect: () => onnew(kind) }]),
      ...(TABLE_KINDS.includes(kind) ? [{ label: t("modengine.outline.as_table"), onselect: () => table(kind) }] : []),
      { label: t("modengine.outline.fold_all"), separatorBefore: kind !== "mod", onselect: all(false) },
      { label: t("modengine.outline.unfold_all"), onselect: all(true) },
    ];
  }

  function table(kind: ThingKind) {
    layout.table = kind;
    engine.show("table");
  }

  /** Up and down go along what is shown; left and right fold a group; F2 and Delete work on a row. */
  function onkeydown(e: KeyboardEvent) {
    const now = document.activeElement as HTMLElement;
    if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
      if (now.matches("[data-row]")) e.key === "ArrowLeft" && before(now, ".fold")?.focus();
      else if (now.matches(".fold") && now.ariaExpanded === String(e.key === "ArrowLeft")) now.click();
      return;
    }
    if ((e.ctrlKey || e.metaKey) && (e.key === "c" || e.key === "v")) {
      const r = groups.flatMap((g) => g.rows).find((x) => x.key === now.dataset.row);
      const it = r && actions(r).find((x) => x.shortcut === (e.key === "c" ? "Ctrl+C" : "Ctrl+V"));
      if (it && !it.disabled) (e.preventDefault(), it.onselect());
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
      const r = groups.flatMap((g) => g.rows).find((x) => x.key === now.dataset.row);
      if (r && live.ready) (e.preventDefault(), tryOut(r));
      return;
    }
    if (e.key === "F2" || e.key === "Delete") {
      const r = groups.flatMap((g) => g.rows).find((x) => x.key === now.dataset.row);
      if (!r) return;
      e.preventDefault();
      const does = actions(r);
      const it = e.key === "F2" ? does.find((x) => x.shortcut === "F2") : does.find((x) => x.shortcut === "Del");
      if (it && !it.disabled) it.onselect();
      return;
    }
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const all = [...(box?.querySelectorAll<HTMLElement>("[data-row], .fold:enabled") ?? [])];
    all[all.indexOf(now) + (e.key === "ArrowDown" ? 1 : -1)]?.focus();
  }

  function before(from: HTMLElement, what: string): HTMLElement | null {
    const all = [...(box?.querySelectorAll<HTMLElement>(`[data-row], ${what}`) ?? [])];
    return all.slice(0, all.indexOf(from)).reverse().find((x) => x.matches(what)) ?? null;
  }

  /** From the filter into what it found: Enter opens the first, the arrow goes to it. */
  function onfilter(e: KeyboardEvent) {
    if (e.key === "Escape") filter = "";
    else if (e.key === "ArrowDown") box?.querySelector<HTMLElement>("[data-row], .fold:enabled")?.focus();
    else if (e.key === "Enter" && q) box?.querySelector<HTMLElement>("[data-row]")?.click();
    else return;
    e.preventDefault();
  }

  let lastPicked = "";
  // A row picked elsewhere (a problem, "Go to anything") comes into view.
  $effect(() => {
    const r = outline.row;
    if (!r) return;
    untrack(() => {
      // What the filter hides is not what was asked for: the filter goes.
      if (r.key !== lastPicked && r.things.length > 0 && !matches(r)) filter = "";
      lastPicked = r.key;
      if (folded[r.group] !== false && !groups.some((g) => g.kind === r.group && g.open)) folded = { ...folded, [r.group]: false };
      void tick().then(() => box?.querySelector('[aria-current="true"]')?.scrollIntoView({ block: "nearest" }));
    });
  });
</script>

<section class="outline" aria-label={t("modengine.outline.outline")}>
  <div class="tools">
    <input type="search" placeholder={t("modengine.outline.filter")} aria-label={t("modengine.outline.filter")} bind:value={filter} onkeydown={onfilter} />
    <div class="which" role="group" aria-label={t("modengine.outline.which")}>
      <button type="button" aria-pressed={!outline.withGame} onclick={() => (outline.withGame = false)}>{t("modengine.outline.in_this_mod")}</button>
      <button type="button" aria-pressed={outline.withGame} onclick={() => (outline.withGame = true)}>{t("modengine.outline.the_games_too")}</button>
    </div>
  </div>
  {#if outline.data?.unread.length}
    <button type="button" class="unread" onclick={() => void outline.goTo(outline.problems.find((d) => d.severity === "error" && d.path && outline.data?.unread.includes(d.path)))}>{t("modengine.outline.unread_kept", { files: outline.data.unread.join(", ") })}</button>
  {/if}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="list" bind:this={box} {onkeydown}>
    {#each groups as g (g.kind)}
      <div class="group">
        <button type="button" class="fold" aria-expanded={g.open} disabled={q !== ""} onclick={() => (folded = { ...folded, [g.kind]: g.open })} oncontextmenu={(e) => (e.preventDefault(), (menuFor = { kind: g.kind, at: new DOMRect(e.clientX, e.clientY, 0, 0) }))}>
          {#if g.open}<IconChevronDown />{:else}<IconChevronRight />{/if}
          <KindIcon kind={g.kind} />
          <span class="name" title={kindLabel(g.kind)}>{kindLabel(g.kind)}</span>
          {#if q || g.mine > 0}<span class="count">{q ? g.rows.length : g.mine}</span>{/if}
        </button>
        {#if TABLE_KINDS.includes(g.kind) && (g.mine > 1 || g.listed)}
          <IconButton class="table" icon={IconTable} label={t("modengine.outline.as_table")} onclick={() => table(g.kind)} />
        {/if}
        {#if g.kind !== "mod"}
          <IconButton icon={IconPlus} label={t("modengine.outline.new_in", { kind: kindLabel(g.kind) })} onclick={() => onnew(g.kind)} />
        {/if}
      </div>
      {#snippet thing(r: Row)}
        {@const trouble = r.things.length > 0 ? troubleOf(r, outline.problems) : null}
        {@const current = outline.row?.key === r.key}
        <div class={["row", { current, game: r.things.length === 0, off: isOff(r) }]}>
          <button type="button" class="thing" data-row={r.key} aria-current={current ? "true" : undefined} title={[r.id && r.id !== r.label ? `${r.label} (${r.id})` : r.label, r.game?.about].filter(Boolean).join("\n")} onclick={(e) => void outline.show(r).then(() => (e.detail === 0 || e.detail > 1) && onopen()).catch(() => {})} oncontextmenu={(e) => menu(e, r)}>
            {#if trouble}<span class={["trouble", trouble]} aria-label={trouble === "error" ? t("modengine.common.errors", { count: 1 }) : t("modengine.common.warnings", { count: 1 })}>{#if trouble === "error"}<IconDanger />{:else}<IconWarn />{/if}</span>{/if}
            <span class="name">{r.label}</span>
            {#if r.replaces && r.group !== "patch"}<span class="swap" title={t("modengine.outline.replaces")}><IconReset /></span>{/if}
            {#if outline.fresh.has(r.key)}<span class="fresh">{t("modengine.outline.added")}</span>{/if}
            <span class="detail" title={detail(r)}>{detail(r)}</span>
          </button>
          <IconButton class="more" icon={IconMore} label={t("modengine.outline.more_for", { name: r.label })} onclick={(e: MouseEvent) => menu(e, r)} />
        </div>
        {#if r.group === "code" && more.has(r.id)}<p class="none">{t("modengine.outline.more_by_code", { count: more.get(r.id) ?? 0 })}</p>{/if}
      {/snippet}
      <LazyRows items={g.rows} key={(r) => r.key} row={thing} within={box} height="(var(--qm-row-h) - 2px)" keep={[g.rows.findIndex((r) => r.key === outline.row?.key)]} />
    {:else}
      {#if theirs.length === 0}
        <div class="none">
          <p>{q ? t("modengine.outline.nothing_found") : t("modengine.outline.nothing_yet")}</p>
          {#if !q}<Button size="sm" onclick={() => onnew("weapon")}>{t("modengine.outline.add_something")}</Button>{/if}
          {#if !outline.withGame}<Button size="sm" onclick={() => (outline.withGame = true)}>{q ? t("modengine.outline.look_in_the_games") : t("modengine.outline.show_the_games")}</Button>{/if}
          {#if q}<Button size="sm" onclick={() => (filter = "")}>{t("modengine.outline.clear_filter")}</Button>{/if}
        </div>
      {/if}
    {/each}
    {#each theirs as g (`${g.plugin}:${g.kind.id}`)}
      {@const key = `${g.plugin}:${g.kind.id}`}
      {@const open = q !== "" || !closed[key]}
      <div class="group">
        <button type="button" class="fold" aria-expanded={open} disabled={q !== ""} onclick={() => (closed[key] = open)}>
          {#if open}<IconChevronDown />{:else}<IconChevronRight />{/if}
          <KindIcon kind="plugin" />
          <span class="name">{qm(g.kind.name)}</span>
          {#if g.count > 0}<span class="count">{g.count}</span>{/if}
        </button>
        {#if g.kind.new}
          <IconButton icon={IconPlus} label={t("modengine.outline.new_in", { kind: qm(g.kind.name) })} onclick={() => plugins.show(g.plugin, { type: "new", kind: g.kind.id })} />
        {/if}
      </div>
      {#each open ? g.rows : [] as r (r.path)}
        {@const at = plugins.live[g.plugin]?.state.open}
        {@const current = engine.view === `plugin:${g.plugin}` && at?.kind === g.kind.id && at.id === r.id}
        <div class={["row", { current }]}>
          <button type="button" class="thing" data-row aria-current={current ? "true" : undefined} title={r.path} onclick={() => plugins.show(g.plugin, { type: "open", kind: g.kind.id, ...r })}><span class="name">{r.id}</span></button>
          <IconButton class="more" icon={IconFile} label={t("modengine.outline.show_in_files")} onclick={() => onfile(r.path)} />
        </div>
      {/each}
    {/each}
    {#each idle as p (p.id)}
      <p class="idle"><span>{t("modengine.plugins.idle", { name: p.name })}</span> <Button size="sm" onclick={() => onplugin(p.id)}>{t("modengine.plugins.turn_on")}</Button></p>
    {/each}
  </div>
</section>

<Menu
  bind:open={() => menuFor !== null, (v) => !v && (menuFor = null)}
  anchor={menuFor ? { getBoundingClientRect: () => menuFor?.at ?? new DOMRect() } : null}
  label={menuFor ? ("row" in menuFor ? menuFor.row.label : kindLabel(menuFor.kind)) : undefined}
  {items}
/>

<NameDialog
  says
  bind:open={() => naming !== null, (v) => !v && (naming = null)}
  title={naming?.copy ? t("modengine.outline.duplicate") : t("modengine.outline.rename_id")}
  label={t("modengine.outline.id")}
  initial={naming ? (naming.copy ? `${naming.row.id}_2` : naming.row.id) : ""}
  submitLabel={naming?.copy ? t("modengine.outline.duplicate") : t("common.rename")}
  onsubmit={named}
/>

<ConfirmDialog
  bind:open={() => deleting !== null, (v) => !v && (deleting = null)}
  title={deleting?.replaces ? t("modengine.outline.put_back_title", { name: deleting.label }) : t("modengine.outline.delete_title", { name: deleting?.label ?? "" })}
  body={deleting && isFile(deleting) ? t("modengine.outline.delete_file") : t("modengine.outline.delete_table", { file: deleting?.things[0]?.file ?? "" })}
  confirmLabel={deleting?.replaces ? t("modengine.outline.put_back") : t("common.delete")}
  onconfirm={() => deleting && void outline.takeOut([deleting]).catch(() => {})}
/>

<style>
  .outline {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  .tools {
    display: grid;
    gap: var(--qm-space-2);
    padding: var(--qm-space-2);
    border-bottom: 1px solid var(--qm-border);
  }

  .tools input {
    min-width: 0;
    height: calc(var(--qm-row-h) - 2px);
    padding: 0 var(--qm-space-2);
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-field);
    color: var(--qm-text);
    font: inherit;
  }

  .which {
    display: flex;
    border: 1px solid var(--qm-edge);
    border-radius: var(--qm-radius-sm);
    overflow: hidden;
  }

  .which button {
    flex: 1 1 auto;
    min-height: calc(var(--qm-row-h) - 4px);
    padding: 0 var(--qm-space-2);
    border: 0;
    background: none;
    color: var(--qm-text-muted);
  }

  .which button[aria-pressed="true"] {
    background: var(--qm-raised);
    color: var(--qm-text);
  }

  .list {
    flex: 1;
    min-height: 0;
    overflow: hidden auto;
    padding-bottom: var(--qm-space-4);
  }

  .idle {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--qm-space-2);
    margin: var(--qm-space-2);
    padding: var(--qm-space-2);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    font-size: var(--qm-text-12);
  }

  .group {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    padding-right: var(--qm-space-1);
    border-bottom: 1px solid var(--qm-border);
    background: linear-gradient(var(--qm-band), var(--qm-band)), var(--qm-popover);
  }

  .fold {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--qm-space-2);
    min-width: 0;
    min-height: var(--qm-row-h);
    padding: 0 0 0 var(--qm-space-2);
    border: 0;
    background: none;
    font-weight: 600;
    text-align: left;
  }

  .fold:disabled {
    opacity: 1;
  }

  .fold .name {
    flex: 0 1 auto;
  }

  .count {
    margin-left: auto;
    padding-right: var(--qm-space-1);
    color: var(--qm-text-muted);
    font-weight: 400;
  }

  .row {
    position: relative;
    display: flex;
    align-items: center;
    /* A row picked by keyboard or from elsewhere stops below its group's name. */
    scroll-margin-top: calc(var(--qm-row-h) + 1px);
  }

  .row:hover {
    background: var(--qm-hover);
  }

  .row.current {
    background: var(--qm-raised);
  }

  .thing {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--qm-space-2);
    min-width: 0;
    min-height: calc(var(--qm-row-h) - 2px);
    padding: 0 var(--qm-space-3) 0 calc(var(--qm-space-5) + var(--qm-space-2));
    scroll-margin-top: calc(var(--qm-row-h) + 1px);
    border: 0;
    background: none;
    text-align: left;
  }

  .thing:focus-visible,
  .fold:focus-visible {
    box-shadow: inset 0 0 0 2px var(--qm-text);
  }

  /* The name keeps its room; what is beside it gives way first. */
  .name {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .thing .name {
    flex-shrink: 1;
  }

  .detail {
    flex: 0 999 auto;
    min-width: 0;
    margin-left: auto;
    overflow: hidden;
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .game .name {
    color: var(--qm-text-muted);
  }

  .off .name {
    text-decoration: line-through;
  }

  .swap,
  .trouble {
    display: inline-flex;
    flex: none;
  }

  .swap {
    color: var(--qm-text-muted);
  }

  .swap :global(.qm-icon),
  .trouble :global(.qm-icon) {
    width: 13px;
    height: 13px;
  }

  .trouble {
    margin-left: calc(-1 * (13px + var(--qm-space-2)));
    color: var(--qm-warn);
  }

  .trouble.error {
    color: var(--qm-danger);
  }

  .group :global(.table) {
    opacity: 0;
  }

  .group:is(:hover, :focus-within) :global(.table) {
    opacity: 1;
  }

  .row :global(.more) {
    position: absolute;
    right: var(--qm-space-1);
    opacity: 0;
  }

  .row:is(:hover, :focus-within, .current) :global(.more) {
    opacity: 1;
  }

  /* The row's text makes room for the button instead of keeping it free in every row. */
  .row:is(:hover, :focus-within, .current) .thing {
    padding-right: calc(var(--qm-row-h) + var(--qm-space-1));
  }

  .fresh {
    flex: none;
    color: var(--qm-ok);
    font-size: var(--qm-text-12);
  }

  div.none {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-2);
    padding-left: var(--qm-space-3);
  }

  div.none p {
    flex: 1 0 100%;
    margin: 0;
  }

  .none,
  .unread {
    margin: 0;
    padding: var(--qm-space-2) var(--qm-space-3) var(--qm-space-2) calc(var(--qm-space-5) + var(--qm-space-2));
    color: var(--qm-text-muted);
    font-size: var(--qm-text-12);
  }

  .unread {
    padding-left: var(--qm-space-3);
    border: 0;
    background: none;
    text-align: left;
    border-bottom: 1px solid var(--qm-border);
    color: var(--qm-danger);
  }
</style>
