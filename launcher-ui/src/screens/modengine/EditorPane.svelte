<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { untrack } from "svelte";
  import CodeEditor, { type EditorProblem } from "../../components/CodeEditor.svelte";
  import { Button, Callout, EmptyState } from "../../components/ui";
  import { changesOf } from "../../lib/engine/changes";
  import { completionFor } from "../../lib/engine/completion";
  import { luaSaid, tomlSaid, type Said } from "../../lib/engine/hover";
  import { namedKind } from "../../lib/engine/inspect";
  import { pictureKey, soundKey } from "../../lib/engine/keys";
  import type { Field } from "../../lib/engine/mapedit";
  import { GROUPS, groupOf } from "../../lib/engine/things";
  import { fixed, languageOf, offsetOf, plainWord, rangeOf } from "../../lib/engine/text";
  import { isMain } from "../../lib/engine/tree";
  import { engine, isDirty } from "../../lib/stores/engine.svelte";
  import { live } from "../../lib/stores/live.svelte";
  import { outline } from "../../lib/stores/outline.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";
  import { search } from "../../lib/stores/search.svelte";

  interface Props {
    onnew: () => void;
    /** Opens a file of the mod where it belongs. */
    onfile: (path: string) => void;
  }

  let { onnew, onfile }: Props = $props();

  let jump = $state<{ offset: number; seq: number; focus: boolean; near: boolean } | null>(null);
  let jumpSeq = 0;

  // A line asked for from elsewhere (a test run's log): shown once, then forgotten.
  $effect(() => {
    const r = engine.jumpRequest;
    if (!r) return;
    untrack(() => {
      const f = engine.files.find((x) => x.path === r.path);
      engine.jumpRequest = null;
      if (!f) return;
      engine.active = r.path;
      jump = { offset: offsetOf(f.text, r.line, r.column ?? null), seq: ++jumpSeq, focus: r.focus, near: r.near };
    });
  });

  const file = $derived(engine.activeFile);

  // The Inspector goes along with the cursor.
  let following: ReturnType<typeof setTimeout> | undefined;
  function follow(path: string, line: number) {
    clearTimeout(following);
    following = setTimeout(() => engine.folder && engine.active === path && outline.follow(path, line), 200);
  }

  /** To what a name stands for: a file of the mod, one of its things or the game's, a line of the
   * game's code; else every place that has it. */
  async function go(what: string, key: string): Promise<void> {
    if (!engine.folder) return;
    clearTimeout(following);
    const near = file?.path.split("/").slice(0, -1).join("/");
    const path = [what, `${near}/${what}`].find((p) => engine.tree.some((e) => !e.folder && e.path === p));
    if (path) return onfile(path);
    const field: Field = { key, kind: "string", help: "" };
    const kind = namedKind(field, "") ?? (soundKey(field) ? "sound" : pictureKey(field) ? "sprite" : null);
    const rows = [...outline.mine.values()].flat().filter((r) => r.id === what && r.things.length > 0);
    const own = rows.find((r) => kind && r.group === groupOf(kind)) ?? rows[0];
    if (own && !(own.key === outline.picked && file && own.things.some((x) => x.file === file.path))) return outline.show(own);
    const groups = kind ? [groupOf(kind)] : GROUPS.map((g) => g[0]);
    await Promise.all(groups.map((g) => outline.readGame(g)));
    const games = groups.flatMap((g) => outline.games(g)).find((r) => r.id === what);
    if (games && file?.path.endsWith(".toml")) return outline.show(games);
    const code = engine.symbols.find((s) => s.name === what);
    if (code) return search.show({ path: code.file, line: code.line, column: 1 }, true);
    search.open(what, false);
  }
  /** Runs lines in the test that is on. */
  function run(code: string) {
    if (!live.ready) return toasts.info(t("modengine.live.not_on"));
    engine.panel = "test";
    void live.run(code);
  }

  const library = $derived(engine.target?.kind === "library" ? engine.target : null);
  const complete = $derived(file && !file.readOnly ? completionFor(file.path, () => engine.symbols, () => engine.api) : undefined);

  function hover(text: string, offset: number): Said | null {
    if (!file) return null;
    if (file.path.endsWith(".lua")) return luaSaid(text, offset, engine.api, engine.symbols);
    return file.path.endsWith(".toml") ? tomlSaid(file.path, text, offset) : null;
  }

  /** The lines that are not in the file yet. */
  const fresh = $derived(file && isDirty(file) ? changesOf(file.savedText, file.text).filter((c) => c.now.length > 0).map((c) => ({ from: c.line, to: c.line + c.now.length - 1, kind: "changed" as const })) : []);

  /** The underlines: the fast checks, and the full check's findings while the file is as it was saved. */
  const marks = $derived.by((): EditorProblem[] => {
    if (!file) return [];
    const list = [...file.problems];
    if (!isDirty(file)) {
      for (const d of engine.lint?.diagnostics ?? []) {
        if (d.path === file.path && !list.some((x) => x.line === d.line && x.message === d.message)) list.push(d);
      }
    }
    return list.flatMap((d) => {
      const r = rangeOf(file.text, d);
      return r ? [{ ...r, severity: d.severity, message: d.message, fixes: file.readOnly ? undefined : d.fixes.map((x) => ({ name: t("modengine.problems.change_to", { to: plainWord(x.new) }), go: () => engine.edit(file.path, fixed(file.text, d.line, x.old, x.new)) })) }] : [];
    });
  });
</script>

<section class="pane" aria-label={t("modengine.editor_pane.editor")}>
  {#if library}
    <Callout tone="info" title={t("modengine.editor_pane.read_only")}>
      {t("modengine.editor_pane.library_text", { name: library.name })}
      {#snippet action()}
        <Button size="sm" disabled={engine.copying} onclick={() => engine.copyToWorkspace(library).catch(() => {})}>{t("modengine.common.copy_to_workspace")}</Button>
      {/snippet}
    </Callout>
  {/if}

  {#if file?.changedOnDisk}
    <Callout tone="warn" title={t("modengine.editor_pane.changed_on_disk")}>
      {t("modengine.editor_pane.changed_text", { path: file.path })}
      {#snippet action()}
        <div class="row">
          <Button size="sm" variant="ghost" onclick={() => (engine.panel = "changes")}>{t("modengine.editor_pane.what_differs")}</Button>
          <Button size="sm" onclick={() => engine.reload(file.path)}>{t("modengine.editor_pane.reload")}</Button>
          <Button size="sm" variant="ghost" onclick={() => engine.save(file.path, true)}>{t("modengine.editor_pane.keep_mine")}</Button>
        </div>
      {/snippet}
    </Callout>
  {/if}

  <div class="editor">
    {#if file}
      <CodeEditor
        text={file.text}
        docKey={file.path}
        keep={engine.folder ? `${engine.folder}/${file.path}` : undefined}
        language={languageOf(file.path)}
        label={file.readOnly ? t("modengine.editor_pane.viewing", { path: file.path }) : t("modengine.editor_pane.editing", { path: file.path })}
        readOnly={file.readOnly}
        problems={marks}
        lineMarks={fresh}
        {complete}
        {hover}
        {jump}
        oncursor={(line) => follow(file.path, line)}
        ongo={(what, key) => void go(what, key).catch(() => {})}
        onchange={(t) => engine.edit(file.path, t)}
        onsave={() => engine.saveAndCheck(file.path)}
        onrun={file.path.endsWith(".lua") ? run : undefined}
        onundo={() => engine.back(file.path)}
        onredo={() => engine.again(file.path)}
      />
    {:else}
      <EmptyState title={t("modengine.editor_pane.no_file_open")} body={t("modengine.editor_pane.no_file_text")}>
        {#snippet action()}
          <div class="row">
            {#each engine.tree.filter((e) => isMain(e.path)) as e (e.path)}<Button size="sm" onclick={() => void engine.open(e.path).catch(() => {})}>{t("common.open")} {e.path}</Button>{/each}
            {#if engine.folder}<Button size="sm" onclick={onnew}>{t("modengine.frame.new")}</Button>{/if}
          </div>
        {/snippet}
      </EmptyState>
    {/if}
  </div>
</section>

<style>
  .pane {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    gap: var(--qm-space-2);
  }

  .editor {
    flex: 1;
    min-height: 0;
  }
</style>
