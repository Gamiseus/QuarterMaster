<script lang="ts">
  import { qm, t } from "../../../lib/i18n.svelte";
  import CodeEditor, { type LineMark } from "../../../components/CodeEditor.svelte";
  import { untrack } from "svelte";
  import { Badge, Button, Callout, Combo, EmptyState, Menu, Switch } from "../../../components/ui";
  import { IconPlus, IconSearch } from "../../../components/icons";
  import type { StudioPatchKind } from "../../../lib/bindings";
  import { matchText } from "../../../lib/engine/studio";
  import { engine } from "../../../lib/stores/engine.svelte";
  import { search } from "../../../lib/stores/search.svelte";
  import { studio } from "../../../lib/stores/studio.svelte";
  import Dock from "../Dock.svelte";
  import PatchForm from "./PatchForm.svelte";

  interface Props {
    folder: string;
  }

  let { folder }: Props = $props();

  let pane = $state<"game" | "result">("game");
  let jump = $state<{ offset: number; seq: number; focus: boolean } | null>(null);
  let jumpSeq = 0;

  $effect(() => {
    const f = folder;
    studio.load(f).catch(() => {});
  });

  const fileItems = $derived(
    (studio.files?.files ?? []).map((f) => ({ value: f.path, label: f.path, note: f.changed_by > 0 ? t("modengine.studio_view.changed_by", { count: f.changed_by }) : undefined })),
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

  async function newPatch(kind: StudioPatchKind) {
    if (studio.dirty && !(await engine.confirmLeave())) return;
    studio.newPatch(kind);
  }

  /** Enter on a line of the game's code starts a patch there. */
  function patchKey(e: KeyboardEvent) {
    if (e.key !== "Enter" || e.ctrlKey || e.altKey || e.shiftKey || !studio.selection || studio.draft || !(e.target as HTMLElement).closest(".cm-content")) return;
    e.preventDefault();
    e.stopPropagation();
    void newPatch("pattern");
  }

  // A line asked for, from the search or by a patch that was opened.
  $effect(() => {
    const at = studio.shown;
    untrack(() => {
      if (at.seq === 0) return;
      pane = "game";
      goToLine(at.line, at.focus);
    });
  });

  /** Scrolls the game file to the start of `line` (1-based). */
  function goToLine(line: number, focus = true) {
    const f = studio.file;
    if (!f) return;
    jump = { offset: f.text.split("\n").slice(0, line - 1).join("\n").length + (line > 1 ? 1 : 0), seq: ++jumpSeq, focus };
  }
</script>

<Dock tabs={studio.draft ? [{ id: "patch", label: studio.editing ? t("modengine.studio_view.edit_patch") : t("modengine.studio_view.new_patch"), content: form }] : []} />
{#snippet form()}<PatchForm />{/snippet}

<section class="qm-tool" aria-label={t("modengine.studio_view.patch_studio")}>
  <div class="qm-tool-bar">
    <Menu
      items={[
        { label: t("modengine.studio_view.pattern"), description: t("modengine.studio_view.pattern_text"), onselect: () => void newPatch("pattern") },
        { label: t("modengine.studio_view.regex"), description: t("modengine.studio_view.regex_text"), onselect: () => void newPatch("regex") },
        { label: t("modengine.studio_view.module"), description: t("modengine.studio_view.module_text"), onselect: () => void newPatch("module") },
        { label: t("modengine.studio_view.copy"), description: t("modengine.studio_view.copy_text"), onselect: () => void newPatch("copy") },
      ]}
    >
      {#snippet trigger({ props })}<Button {...props} size="sm"><IconPlus /> {t("modengine.studio_view.new_patch")}</Button>{/snippet}
    </Menu>
    <div class="picker">
      <Combo
        boxed
        label={t("modengine.studio_view.game_file")}
        placeholder={studio.files?.game_ready === false ? t("modengine.studio_view.not_read") : t("modengine.studio_view.pick_file")}
        items={fileItems}
        disabled={!studio.files?.game_ready}
        value={studio.file?.path ?? ""}
        onchange={(v) => fileItems.some((f) => f.value === v) && void studio.openFile(v).catch(() => {})}
      />
    </div>
    <Switch label={t("modengine.studio_view.other_mods_changes")} checked={studio.withMods} onCheckedChange={(v: boolean) => studio.setWithMods(v)} />
    <div class="qm-segments" role="group" aria-label={t("common.show")}>
      <Button size="sm" variant="ghost" aria-pressed={pane === "game"} onclick={() => (pane = "game")}>{t("modengine.studio_view.game_file")}</Button>
      <Button size="sm" variant="ghost" aria-pressed={pane === "result"} disabled={!studio.draft} onclick={() => (pane = "result")}>{t("modengine.studio_view.result")}</Button>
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
                {#each studio.matches.lines as l (l)}<button type="button" class="qm-link" onclick={() => goToLine(l)}>{t("mods.anchor_picker.line", { line: l })}</button>{/each}
              </span>
            {/if}
          {/if}
          <span class="spacer"></span>
          {#if !studio.draft}<Button size="sm" variant="primary" title={t("modengine.studio_view.patch_here_title")} onclick={() => void newPatch("pattern")}>{t("modengine.studio_view.patch_here")}</Button>{/if}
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
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="code" onkeydowncapture={patchKey}>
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
      <EmptyState title={t("modengine.studio_view.pick_a_game_file")} body={t("modengine.studio_view.pick_text")}>
        {#snippet action()}<Button size="sm" disabled={!studio.files?.game_ready} onclick={() => search.open("", true)}><IconSearch /> {t("modengine.search.the_games_files")}</Button>{/snippet}
      </EmptyState>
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

<style>
  .picker {
    flex: 0 1 24em;
    min-width: 12em;
  }

  .sel-bar {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-1) var(--qm-space-2);
    min-height: calc(var(--qm-row-h) + var(--qm-space-1));
    padding: 2px var(--qm-space-3);
    border-bottom: 1px solid var(--qm-border);
    font-size: var(--qm-text-12);
  }

  .tools,
  .places {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 2px var(--qm-space-2);
  }

  .mono {
    font-family: var(--qm-font-mono);
  }

  .spacer {
    flex: 1;
  }

  .note {
    margin: 0;
    padding: var(--qm-space-1) var(--qm-space-3);
    font-size: var(--qm-text-12);
  }

  .warn {
    color: var(--qm-warn);
  }

  .code {
    flex: 1;
    min-height: 0;
  }
</style>
