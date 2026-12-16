<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import CodeEditor, { type LineMark } from "../../../components/CodeEditor.svelte";
  import { Badge, Button, Callout, EmptyState, Menu, Select, Switch } from "../../../components/ui";
  import type { StudioPatch, StudioPatchKind } from "../../../lib/bindings";
  import { matchText } from "../../../lib/engine/studio";
  import { engine } from "../../../lib/stores/engine.svelte";
  import { sameRef, studio } from "../../../lib/stores/studio.svelte";
  import PatchForm from "./PatchForm.svelte";

  interface Props {
    folder: string;
  }

  let { folder }: Props = $props();

  let pane = $state<"game" | "result">("game");
  let jump = $state<{ offset: number; seq: number } | null>(null);
  let jumpSeq = 0;

  $effect(() => {
    const f = folder;
    studio.load(f).catch(() => {});
  });

  const fileItems = $derived(
    (studio.files?.files ?? []).map((f) => ({ value: f.path, label: f.changed_by > 0 ? t("modengine.studio_view.changed_by", { path: f.path, count: f.changed_by }) : f.path })),
  );

  const gameMarks = $derived.by((): LineMark[] => {
    const marks: LineMark[] = [];
    if (studio.withMods && studio.file?.with_mods) {
      for (const r of studio.file.runs) marks.push({ from: r.start, to: r.end, kind: "mod", title: `${r.patch_name || r.patch_id} (${r.mod_id})` });
    }
    if (studio.selection) marks.push({ from: studio.selection.from, to: studio.selection.to, kind: "chosen" });
    return marks;
  });

  const resultMarks = $derived(
    (studio.preview?.changed ?? []).map((r): LineMark => ({ from: r.start, to: r.end, kind: r.mine ? "mine" : "changed" })),
  );

  const outcome = $derived.by(() => {
    const p = studio.preview;
    if (!p) return null;
    const o = p.outcome;
    switch (o.kind) {
      case "applied":
        return { tone: "ok" as const, text: t("modengine.studio_view.applies", { count: o.matched }) };
      case "no_match":
        return { tone: "danger" as const, text: t("modengine.studio_view.no_match") };
      case "wrong_count":
        return { tone: "warn" as const, text: t("modengine.studio_view.wrong_count", { count: o.matched, expected: o.expected }) };
      case "skipped":
        return { tone: "warn" as const, text: t("mods.common.state_skipped") };
      case "refused":
        return { tone: "danger" as const, text: t("modengine.studio_view.refused") };
      default:
        return { tone: "warn" as const, text: o.messages[0] ?? t("modengine.studio_view.not_yet") };
    }
  });

  const KIND_LABEL: Record<StudioPatchKind, string> = { pattern: "Pattern", regex: "Regex", module: "Module", copy: "Copy" };

  function newPatch(kind: StudioPatchKind) {
    if (studio.dirty) return;
    studio.newPatch(kind);
  }

  async function open(p: StudioPatch) {
    if (studio.dirty) return;
    await studio.edit(p);
    pane = "game";
    if (studio.selection) goToLine(studio.selection.from);
  }

  /** Scrolls the game file to the start of `line` (1-based). */
  function goToLine(line: number) {
    const f = studio.file;
    if (!f) return;
    jump = { offset: f.text.split("\n").slice(0, line - 1).join("\n").length + (line > 1 ? 1 : 0), seq: ++jumpSeq };
  }
</script>

<div class="studio">
  <section class="left" aria-label={t("modengine.studio_view.game_code")}>
    <div class="bar">
      <div class="picker">
        <Select
          label={t("modengine.studio_view.game_file")}
          hideLabel
          placeholder={studio.files?.game_ready === false ? t("modengine.studio_view.not_read") : t("modengine.studio_view.pick_file")}
          items={fileItems}
          disabled={!studio.files?.game_ready}
          bind:value={() => studio.file?.path, (v) => v && studio.openFile(v).catch(() => {})}
        />
      </div>
      <Switch label={t("modengine.studio_view.other_mods_changes")} checked={studio.withMods} onCheckedChange={(v: boolean) => void studio.setWithMods(v)} />
      <div class="seg" role="group" aria-label={t("common.show")}>
        <button type="button" aria-pressed={pane === "game"} onclick={() => (pane = "game")}>{t("modengine.studio_view.game_file")}</button>
        <button type="button" aria-pressed={pane === "result"} disabled={!studio.draft} onclick={() => (pane = "result")}>{t("modengine.studio_view.result")}</button>
      </div>
    </div>

    {#if studio.files?.game_ready === false}
      <Callout tone="info" title={t("modengine.studio_view.no_game_files_yet")}>{t("modengine.studio_view.quartermaster_reads_the_game_s")}</Callout>
    {/if}

    {#if pane === "game"}
      {#if studio.file}
        <div class="sel-bar" aria-live="polite">
          {#if studio.selection}
            <span class="mono">{studio.selection.to !== studio.selection.from ? t("modengine.studio_view.lines_range", { from: studio.selection.from, to: studio.selection.to }) : t("modengine.studio_view.line_one", { line: studio.selection.from })}</span>
            {#if studio.matches}
              {@const m = matchText(studio.matches.count)}
              <Badge tone={m.tone}>{m.text}</Badge>
              {#if studio.matches.count > 1}
                <span class="places">
                  {#each studio.matches.lines as l (l)}<button type="button" class="link" onclick={() => goToLine(l)}>{t("mods.anchor_picker.line", { line: l })}</button>{/each}
                </span>
              {/if}
            {/if}
            <span class="spacer"></span>
            <span class="tools" role="group" aria-label={t("modengine.studio_view.chosen_lines")}>
              <Button size="sm" variant="ghost" onclick={() => studio.extend(true)}>{t("modengine.studio_view.extend_up")}</Button>
              <Button size="sm" variant="ghost" onclick={() => studio.extend()}>{t("modengine.studio_view.extend_down")}</Button>
              <Button size="sm" variant="ghost" disabled={studio.selection.from === studio.selection.to} onclick={() => studio.shrink()}>{t("modengine.studio_view.shrink")}</Button>
            </span>
          {:else}
            <span class="qm-muted">{t("modengine.studio_view.click_a_line_or_drag")}</span>
          {/if}
        </div>
        {#if studio.withMods && !studio.file.with_mods}
          <p class="qm-muted note">{t("modengine.studio_view.no_mod_in_the_active")}</p>
        {/if}
        <div class="code">
          <CodeEditor
            text={studio.file.text}
            docKey={`game:${studio.file.path}:${studio.file.with_mods}`}
            language="lua"
            label={t("modengine.studio_view.game_file_label", { path: studio.file.path })}
            readOnly
            lineMarks={gameMarks}
            {jump}
            onselectlines={(r) => studio.select(r)}
          />
        </div>
      {:else}
        <EmptyState title={t("modengine.studio_view.pick_a_game_file")} body={t("modengine.studio_view.pick_text")} />
      {/if}
    {:else if studio.preview}
      <div class="sel-bar" aria-live="polite">
        {#if outcome}<Badge tone={outcome.tone}>{outcome.text}</Badge>{/if}
        {#if studio.preview.compile_error}
          <Badge tone="danger">{t("modengine.studio_view.lua_error", { error: studio.preview.compile_error })}</Badge>
        {:else if studio.preview.compile_checked && studio.preview.outcome.kind === "applied"}
          <Badge tone="ok">{t("modengine.studio_view.compiles")}</Badge>
        {/if}
        {#if studio.previewing}<span class="qm-muted">{t("modengine.studio_view.working_it_out")}</span>{/if}
      </div>
      {#if studio.preview.mod_in_base}
        <p class="qm-muted note">{t("modengine.studio_view.the_active_profile_loads_this")}</p>
      {/if}
      {#each studio.preview.outcome.messages as m, i (i)}<p class="note warn">{qm(m)}</p>{/each}
      <div class="code">
        <CodeEditor
          text={studio.preview.text}
          docKey={`result:${studio.preview.target}`}
          language="lua"
          label={t("modengine.studio_view.result_label", { path: studio.preview.target })}
          readOnly
          lineMarks={resultMarks}
        />
      </div>
    {:else}
      <EmptyState title={t("modengine.studio_view.no_result_yet")} body={t("modengine.studio_view.no_result_text")} />
    {/if}
  </section>

  <section class="right" aria-label={t("modengine.studio_view.patch_studio")}>
    {#if studio.draft}
      <h2 class="qm-stencil head">{studio.editing ? t("modengine.studio_view.edit_patch") : t("modengine.studio_view.new_patch")}</h2>
      <PatchForm />
    {:else}
      <div class="list-head">
        <h2 class="qm-stencil head">{t("modengine.studio_view.patches_of", { name: engine.projects?.projects.find((p) => p.folder === folder)?.name ?? folder })}</h2>
        <Menu
          align="end"
          items={[
            { label: t("modengine.studio_view.pattern"), description: t("modengine.studio_view.pattern_text"), onselect: () => newPatch("pattern") },
            { label: t("modengine.studio_view.regex"), description: t("modengine.studio_view.regex_text"), onselect: () => newPatch("regex") },
            { label: t("modengine.studio_view.module"), description: t("modengine.studio_view.module_text"), onselect: () => newPatch("module") },
            { label: t("modengine.studio_view.copy"), description: t("modengine.studio_view.copy_text"), onselect: () => newPatch("copy") },
          ]}
        >
          {#snippet trigger({ props })}
            <Button {...props} size="sm" variant="primary">{t("modengine.studio_view.new_patch")}</Button>
          {/snippet}
        </Menu>
      </div>
      {#if (studio.patches?.patches.length ?? 0) === 0}
        <p class="qm-muted">{t("modengine.studio_view.this_mod_has_no_patches")}</p>
      {:else}
        <ul class="patches">
          {#each studio.patches?.patches ?? [] as p (`${p.at.file}:${p.at.form}:${p.at.kind}:${p.at.index}`)}
            {@const current = studio.editing !== null && sameRef(studio.editing, p.at)}
            <li class={["patch", { current }]}>
              <div class="meta">
                <span class="name">{p.draft.name || p.draft.id}</span>
                <span class="qm-muted small">{KIND_LABEL[p.at.kind]}{#if p.draft.target[0]}, {p.draft.target[0]}{/if}{#if p.at.file !== "qm.toml"}, {t("modengine.studio_view.in_file", { file: p.at.file })}{/if}</span>
              </div>
              {#if p.editable}
                <Button size="sm" variant="ghost" aria-label={t("modengine.studio_view.edit_label", { name: p.draft.name || p.draft.id })} onclick={() => open(p)}>{t("common.edit")}</Button>
              {:else}
                <span class="qm-muted small" title={t("modengine.studio_view.the_patch_studio_writes_qm")}>{t("modengine.studio_view.read_only")}</span>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  </section>
</div>

<style>
  .studio {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(20rem, 28rem);
    gap: var(--qm-space-4);
    flex: 1;
    min-height: 0;
  }

  .left,
  .right {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    min-width: 0;
    min-height: 0;
  }

  .right {
    /* Contains the hidden labels too, so nothing in it reaches past the screen. */
    position: relative;
    overflow: auto;
    padding-right: var(--qm-space-1);
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2) var(--qm-space-4);
  }

  .picker {
    flex: 1;
    min-width: 14rem;
    max-width: 28rem;
  }

  .seg {
    display: inline-flex;
    border: 1px solid var(--qm-border-strong);
    border-radius: var(--qm-radius-sm);
    overflow: hidden;
  }

  .seg button {
    padding: var(--qm-space-1) var(--qm-space-3);
    border: 0;
    background: none;
    color: var(--qm-text-muted);
    font: inherit;
    font-size: var(--qm-text-13);
    cursor: pointer;
  }

  .seg button[aria-pressed="true"] {
    background: color-mix(in srgb, var(--qm-accent) 18%, transparent);
    color: var(--qm-text);
  }

  .seg button:disabled {
    cursor: default;
    opacity: 0.5;
  }

  .sel-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
    min-height: var(--qm-row-h);
    font-size: var(--qm-text-13);
  }

  .tools {
    display: inline-flex;
    flex: none;
    gap: 2px;
  }

  .places {
    display: inline-flex;
    gap: var(--qm-space-2);
  }

  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--qm-accent-text);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }

  .mono {
    font-family: var(--qm-font-mono);
  }

  .spacer {
    flex: 1;
  }

  .note {
    margin: 0;
    font-size: var(--qm-text-12);
  }

  .warn {
    color: var(--qm-warn);
  }

  .code {
    flex: 1;
    min-height: 0;
  }

  .head {
    margin: 0;
    font-size: var(--qm-text-13);
    color: var(--qm-text-muted);
  }

  .list-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--qm-space-2);
  }

  .patches {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .patch {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
    padding: var(--qm-space-2);
    border: 1px solid transparent;
    border-radius: var(--qm-radius-sm);
  }

  .patch.current {
    border-color: var(--qm-accent);
  }

  .meta {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .name {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .small {
    font-size: var(--qm-text-12);
  }
</style>
