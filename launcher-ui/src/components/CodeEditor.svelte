<script lang="ts" module>
  import { qm } from "../lib/i18n.svelte";
  export interface EditorProblem {
    from: number;
    to: number;
    severity: "error" | "warning" | "info";
    message: string;
    /** What repairs it, offered where it is said. */
    fixes?: { name: string; go: () => void }[];
  }

  /** Where one was in each text, by its `keep`: to be there again after a look at another. */
  const PLACES = new Map<string, { at: number; scroll: StateEffect<unknown> }>();

  /** Lines (1-based, inclusive) drawn with a class: `chosen`, `mod`, `mine` or `changed`. */
  export interface LineMark {
    from: number;
    to: number;
    kind: "chosen" | "mod" | "mine" | "changed";
    /** Shown when the pointer rests on the line. */
    title?: string;
  }
</script>

<script lang="ts">
  import { autocompletion, closeBrackets, closeBracketsKeymap, completionKeymap, type CompletionSource } from "@codemirror/autocomplete";
  import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
  import { json } from "@codemirror/lang-json";
  import { markdown } from "@codemirror/lang-markdown";
  import { bracketMatching, HighlightStyle, indentOnInput, StreamLanguage, syntaxHighlighting } from "@codemirror/language";
  import { lua } from "@codemirror/legacy-modes/mode/lua";
  import { toml } from "@codemirror/legacy-modes/mode/toml";
  import { lintGutter, setDiagnostics } from "@codemirror/lint";
  import { highlightSelectionMatches, search, searchKeymap } from "@codemirror/search";
  import { Compartment, EditorSelection, EditorState, RangeSetBuilder, type Extension, type StateEffect } from "@codemirror/state";
  import {
    Decoration,
    type DecorationSet,
    drawSelection,
    EditorView,
    highlightActiveLine,
    highlightActiveLineGutter,
    hoverTooltip,
    keymap,
    lineNumbers,
    type Tooltip,
  } from "@codemirror/view";
  import { tags } from "@lezer/highlight";
  import { onDestroy, onMount, untrack } from "svelte";
  import type { EditorLanguage } from "../lib/engine/text";

  interface Props {
    /** The text to show. A new `docKey` replaces the whole document with it (open, reload). */
    text: string;
    docKey: string;
    /** The text is come back to at the place it was left, under this name. */
    keep?: string;
    language: EditorLanguage;
    label: string;
    readOnly?: boolean;
    problems?: EditorProblem[];
    complete?: CompletionSource;
    /** Moves the cursor there and scrolls it into view; a new `seq` repeats the jump. */
    jump?: { offset: number; seq: number; focus?: boolean; near?: boolean } | null;
    onchange?: (text: string) => void;
    onsave?: () => void;
    /** What the word at a place stands for, shown while the pointer rests on it. */
    hover?: (text: string, offset: number) => { from: number; to: number; head: string; lines: string[] } | null;
    /** Ctrl and Enter: the lines that are picked, or the one with the cursor. */
    onrun?: (text: string) => void;
    /** Who keeps the steps to take back, when it is not the editor: its text is changed elsewhere too. */
    onundo?: () => void;
    onredo?: () => void;
    /** Lines drawn with a background, such as the lines a patch anchors on. */
    lineMarks?: LineMark[];
    /** The lines the selection covers, each time it changes (1-based, inclusive). */
    onselectlines?: (range: { from: number; to: number }) => void;
    /** The cursor's line, where whoever writes put it. */
    oncursor?: (line: number) => void;
    /** F12 or Ctrl and a click: what is written there, and the key it is the value of. */
    ongo?: (what: string, key: string) => void;
  }

  let {
    text,
    docKey,
    keep,
    language,
    label,
    readOnly = false,
    problems = [],
    complete,
    jump = null,
    onchange,
    onsave,
    hover,
    onrun,
    onundo,
    onredo,
    lineMarks = [],
    onselectlines,
    oncursor,
    ongo,
  }: Props = $props();

  let host: HTMLDivElement;
  let view: EditorView | null = null;
  const lang = new Compartment();
  const editable = new Compartment();
  const completion = new Compartment();
  const marks = new Compartment();
  /** Set while the document is replaced from outside, so no change is reported back. */
  let replacing = false;

  const highlight = HighlightStyle.define([
    { tag: [tags.keyword, tags.controlKeyword, tags.definitionKeyword, tags.operatorKeyword], color: "var(--qm-accent-text)" },
    { tag: [tags.string, tags.special(tags.string)], color: "var(--qm-ok)" },
    { tag: [tags.number, tags.bool, tags.null, tags.atom], color: "var(--qm-info)" },
    { tag: [tags.comment, tags.lineComment, tags.blockComment], color: "var(--qm-text-muted)", fontStyle: "italic" },
    { tag: [tags.propertyName, tags.attributeName, tags.definition(tags.variableName)], color: "var(--qm-warn)" },
    { tag: [tags.heading], color: "var(--qm-accent-text)", fontWeight: "700" },
    { tag: [tags.meta, tags.bracket], color: "var(--qm-text-muted)" },
  ]);

  // Colours come from the launcher's tokens, so every theme, colour vision mode and contrast applies.
  const theme = EditorView.theme({
    "&": { height: "100%", color: "var(--qm-text)", backgroundColor: "var(--qm-canvas)", fontSize: "var(--qm-text-13)" },
    ".cm-scroller": { fontFamily: "var(--qm-font-mono)", lineHeight: "1.55" },
    ".cm-content": { caretColor: "var(--qm-accent)" },
    ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--qm-accent)" },
    "&.cm-focused": { outline: "none" },
    ".cm-gutters": { backgroundColor: "var(--qm-panel)", color: "var(--qm-text-muted)", borderRight: "1px solid var(--qm-border)" },
    ".cm-activeLine": { backgroundColor: "color-mix(in srgb, var(--qm-accent) 7%, transparent)" },
    ".cm-activeLineGutter": { backgroundColor: "color-mix(in srgb, var(--qm-accent) 12%, transparent)", color: "var(--qm-text)" },
    "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, ::selection": {
      backgroundColor: "color-mix(in srgb, var(--qm-accent) 30%, transparent)",
    },
    ".cm-selectionMatch": { backgroundColor: "color-mix(in srgb, var(--qm-info) 18%, transparent)" },
    ".cm-matchingBracket": { outline: "1px solid var(--qm-border-strong)", backgroundColor: "transparent" },
    ".cm-tooltip": { backgroundColor: "var(--qm-popover)", color: "var(--qm-text)", border: "1px solid var(--qm-border-strong)", borderRadius: "var(--qm-radius-sm)" },
    ".cm-tooltip-autocomplete > ul > li[aria-selected]": { backgroundColor: "color-mix(in srgb, var(--qm-accent) 25%, transparent)", color: "var(--qm-text)" },
    ".cm-completionDetail": { color: "var(--qm-text-muted)", fontStyle: "normal", marginLeft: "0.75em" },
    ".cm-completionInfo": { maxWidth: "36ch" },
    ".qm-said": { maxWidth: "52ch", padding: "var(--qm-space-1) var(--qm-space-2)", fontSize: "var(--qm-text-12)" },
    ".qm-said p": { margin: "var(--qm-space-1) 0 0", whiteSpace: "pre-wrap" },
    ".cm-diagnostic-error": { borderLeftColor: "var(--qm-danger)" },
    ".cm-diagnostic-warning": { borderLeftColor: "var(--qm-warn)" },
    ".cm-diagnostic-info": { borderLeftColor: "var(--qm-info)" },
    ".cm-lintRange-error": { backgroundImage: "none", textDecoration: "underline wavy var(--qm-danger)", textUnderlineOffset: "3px" },
    ".cm-lintRange-warning": { backgroundImage: "none", textDecoration: "underline wavy var(--qm-warn)", textUnderlineOffset: "3px" },
    ".cm-lintRange-info": { backgroundImage: "none", textDecoration: "underline dotted var(--qm-info)", textUnderlineOffset: "3px" },
    ".cm-panels": { backgroundColor: "var(--qm-panel)", color: "var(--qm-text)", borderColor: "var(--qm-border)" },
    ".cm-textfield": { backgroundColor: "var(--qm-canvas)", color: "var(--qm-text)", border: "1px solid var(--qm-border-strong)", borderRadius: "var(--qm-radius-sm)" },
    ".cm-button": { backgroundImage: "none", backgroundColor: "var(--qm-raised)", color: "var(--qm-text)", border: "1px solid var(--qm-border-strong)" },
    ".cm-line.qm-mark-chosen": { backgroundColor: "color-mix(in srgb, var(--qm-accent) 22%, transparent)", boxShadow: "inset 3px 0 0 var(--qm-accent)" },
    ".cm-line.qm-mark-mod": { backgroundColor: "color-mix(in srgb, var(--qm-info) 12%, transparent)", boxShadow: "inset 3px 0 0 var(--qm-info)" },
    ".cm-line.qm-mark-mine": { backgroundColor: "color-mix(in srgb, var(--qm-ok) 16%, transparent)", boxShadow: "inset 3px 0 0 var(--qm-ok)" },
    ".cm-line.qm-mark-changed": { backgroundColor: "color-mix(in srgb, var(--qm-warn) 10%, transparent)", boxShadow: "inset 3px 0 0 var(--qm-warn)" },
  });

  function markExtension(list: LineMark[]): Extension {
    if (list.length === 0) return [];
    const sorted = [...list].sort((a, b) => a.from - b.from);
    return EditorView.decorations.of((view): DecorationSet => {
      const doc = view.state.doc;
      const b = new RangeSetBuilder<Decoration>();
      for (const m of sorted) {
        const deco = Decoration.line({ class: `qm-mark-${m.kind}`, attributes: m.title ? { title: m.title } : undefined });
        for (let n = Math.max(1, m.from); n <= Math.min(m.to, doc.lines); n++) b.add(doc.line(n).from, doc.line(n).from, deco);
      }
      return b.finish();
    });
  }

  function languageExtension(l: EditorLanguage): Extension {
    switch (l) {
      case "lua":
        return StreamLanguage.define(lua);
      case "toml":
        return StreamLanguage.define(toml);
      case "json":
        return json();
      case "markdown":
        return markdown();
      default:
        return [];
    }
  }

  function completionExtension(source: CompletionSource | undefined): Extension {
    return source ? autocompletion({ override: [source], activateOnTyping: true }) : [];
  }

  /** The quoted text or the name at a place, whole. */
  function goAt(v: EditorView, at: number): boolean {
    if (!ongo) return false;
    const line = v.state.doc.lineAt(at);
    const on = [...line.text.matchAll(/"([^"]*)"|'([^']*)'|[\p{L}_][\p{L}\p{N}_.:]*/gu)].find((m) => line.from + m.index <= at && at <= line.from + m.index + m[0].length);
    const what = on?.[1] ?? on?.[2] ?? on?.[0];
    if (!on || !what) return false;
    ongo(what, /([\w-]+)\s*=[^=]*$/.exec(line.text.slice(0, on.index))?.[1] ?? "");
    return true;
  }

  function said(v: EditorView, pos: number): Tooltip | null {
    const got = hover?.(v.state.doc.toString(), pos);
    if (!got) return null;
    return {
      pos: got.from,
      end: got.to,
      create: () => {
        const dom = document.createElement("div");
        dom.className = "qm-said";
        const head = dom.appendChild(document.createElement("b"));
        head.textContent = got.head;
        for (const l of got.lines) dom.appendChild(document.createElement("p")).textContent = l;
        return { dom };
      },
    };
  }

  function stateFor(doc: string): EditorState {
    return EditorState.create({
      doc,
      extensions: [
        lineNumbers(),
        highlightActiveLineGutter(),
        highlightActiveLine(),
        onundo ? [] : history(),
        drawSelection(),
        indentOnInput(),
        bracketMatching(),
        hover ? hoverTooltip(said, { hideOnChange: true }) : [],
        closeBrackets(),
        highlightSelectionMatches(),
        search({ top: true }),
        lintGutter(),
        syntaxHighlighting(highlight),
        theme,
        EditorState.tabSize.of(4),
        lang.of(languageExtension(language)),
        editable.of([EditorState.readOnly.of(readOnly), EditorView.editable.of(!readOnly)]),
        completion.of(completionExtension(complete)),
        marks.of(markExtension(lineMarks)),
        // Text that can't be changed takes the keys as well: to look for something, to pick a line.
        EditorView.contentAttributes.of({ "aria-label": label, tabindex: "0" }),
        keymap.of([
          { key: "Mod-s", preventDefault: true, run: () => (onsave?.(), true) },
          {
            key: "Mod-Enter",
            run: (v) => {
              if (!onrun) return false;
              const { from, to, empty } = v.state.selection.main;
              onrun(empty ? v.state.doc.lineAt(from).text : v.state.sliceDoc(from, to));
              return true;
            },
          },
          { key: "F12", run: (v) => goAt(v, v.state.selection.main.head) },
          ...closeBracketsKeymap,
          // Alt and an arrow go back and forward in the window.
          ...defaultKeymap.filter((k) => !/^Alt-Arrow(Left|Right)$/.test(k.key ?? "")),
          ...searchKeymap,
          ...(onundo
            ? [
                { key: "Mod-z", preventDefault: true, run: () => (onundo(), true) },
                { key: "Mod-y", preventDefault: true, run: () => (onredo?.(), true) },
                { key: "Mod-Shift-z", preventDefault: true, run: () => (onredo?.(), true) },
              ]
            : historyKeymap),
          ...completionKeymap,
          indentWithTab,
        ]),
        EditorView.domEventHandlers({
          mousedown: (e, v) => {
            if (!(e.ctrlKey || e.metaKey) || e.button !== 0) return false;
            const at = v.posAtCoords({ x: e.clientX, y: e.clientY });
            return at !== null && goAt(v, at);
          },
        }),
        EditorView.updateListener.of((u) => {
          if (oncursor && !replacing && (u.docChanged || u.transactions.some((t) => t.isUserEvent("select")))) oncursor(u.state.doc.lineAt(u.state.selection.main.head).number);
          if (u.docChanged && !replacing) onchange?.(u.state.doc.toString());
          if (u.selectionSet && !replacing && onselectlines && u.transactions.some((t) => t.isUserEvent("select") || t.isUserEvent("select.pointer"))) {
            const sel = u.state.selection.main;
            onselectlines({ from: u.state.doc.lineAt(sel.from).number, to: u.state.doc.lineAt(sel.to).number });
          }
        }),
      ],
    });
  }

  function applyProblems(list: EditorProblem[]) {
    if (!view) return;
    const len = view.state.doc.length;
    const diagnostics = list.map((p) => ({
      from: Math.min(p.from, len),
      to: Math.min(Math.max(p.to, p.from), len),
      severity: p.severity,
      message: qm(p.message),
      actions: p.fixes?.map((x) => ({ name: x.name, apply: () => x.go() })),
    }));
    view.dispatch(setDiagnostics(view.state, diagnostics));
  }

  let kept: string | undefined;

  function leave() {
    if (view && kept) PLACES.set(kept, { at: view.state.selection.main.head, scroll: view.scrollSnapshot() });
  }

  function comeBack(name: string | undefined) {
    kept = name;
    const was = name ? PLACES.get(name) : undefined;
    if (!view || !was) return;
    replacing = true;
    view.dispatch({ selection: EditorSelection.cursor(Math.min(was.at, view.state.doc.length)), effects: was.scroll });
    replacing = false;
  }

  onMount(() => {
    view = new EditorView({ state: stateFor(text), parent: host });
    applyProblems(problems);
    comeBack(keep);
  });

  onDestroy(() => {
    leave();
    view?.destroy();
  });

  // A new document (another file, a reload): a fresh state, so undo history does not cross files.
  let lastKey = untrack(() => docKey);
  $effect(() => {
    const key = docKey;
    if (!view || key === lastKey) return;
    lastKey = key;
    leave();
    replacing = true;
    view.setState(stateFor(untrack(() => text)));
    replacing = false;
    untrack(() => {
      applyProblems(problems);
      comeBack(keep);
    });
  });

  // The same document changed elsewhere (the inspector, a step taken back, the file on disk): only
  // what differs is replaced, so the cursor and the place on screen stay.
  $effect(() => {
    const next = text;
    if (!view || (!onundo && !readOnly)) return;
    const now = view.state.doc.toString();
    if (now === next) return;
    let from = 0;
    while (from < now.length && now[from] === next[from]) from++;
    let end = 0;
    while (end < now.length - from && end < next.length - from && now[now.length - 1 - end] === next[next.length - 1 - end]) end++;
    replacing = true;
    view.dispatch({ changes: { from, to: now.length - end, insert: next.slice(from, next.length - end) } });
    replacing = false;
  });

  $effect(() => {
    const l = language;
    view?.dispatch({ effects: lang.reconfigure(languageExtension(l)) });
  });

  $effect(() => {
    const ro = readOnly;
    view?.dispatch({ effects: editable.reconfigure([EditorState.readOnly.of(ro), EditorView.editable.of(!ro)]) });
  });

  $effect(() => {
    const c = complete;
    view?.dispatch({ effects: completion.reconfigure(completionExtension(c)) });
  });

  $effect(() => {
    applyProblems(problems);
  });

  $effect(() => {
    const m = lineMarks;
    view?.dispatch({ effects: marks.reconfigure(markExtension(m)) });
  });

  $effect(() => {
    const j = jump;
    if (!view || !j) return;
    const at = Math.min(j.offset, view.state.doc.length);
    view.dispatch({ selection: EditorSelection.cursor(at), effects: EditorView.scrollIntoView(at, j.near ? { y: "nearest", yMargin: 60 } : { y: "center" }) });
    // Only the editor scrolls; focusing must not move the screen around it.
    if (j.focus !== false) view.contentDOM.focus({ preventScroll: true });
  });
</script>

<div class="qm-code-editor" bind:this={host} data-language={language}></div>

<style>
  .qm-code-editor {
    height: 100%;
    min-height: 0;
    overflow: hidden;
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
  }

  .qm-code-editor :global(.cm-editor) {
    height: 100%;
  }
</style>
