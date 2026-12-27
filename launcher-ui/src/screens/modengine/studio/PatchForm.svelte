<script lang="ts">
  import { untrack } from "svelte";
  import { t } from "../../../lib/i18n.svelte";
  import CodeEditor from "../../../components/CodeEditor.svelte";
  import { Button, Checkbox, Combo, ConfirmDialog, Select, TextField, type ComboItem } from "../../../components/ui";
  import type { PatchDraft, StudioPatchKind } from "../../../lib/bindings";
  import { payloadContext } from "../../../lib/engine/studio";
  import { studio } from "../../../lib/stores/studio.svelte";
  import { engine } from "../../../lib/stores/engine.svelte";
  import PanelSection from "../PanelSection.svelte";
  import SaveBar from "../SaveBar.svelte";
  import IdPicker from "./IdPicker.svelte";

  const d = $derived(studio.draft as PatchDraft);
  const kind = $derived(d.kind ?? "pattern");
  const anchored = $derived(kind === "pattern" || kind === "regex");
  const context = $derived(
    anchored && studio.file && d.target[0] === studio.file.path ? payloadContext(studio.file.text, studio.selection, d.position) : { above: [], below: [] },
  );
  let removing = $state(false);
  let leaving = $state(false);
  /** A new draft gives the payload editor a new document (and its own undo history). */
  const payloadKey = $derived(`payload-${studio.draftSeq}`);

  const KINDS: { value: StudioPatchKind; label: string }[] = $derived([
    { value: "pattern", label: t("modengine.patch_form.kind_pattern") },
    { value: "regex", label: t("modengine.patch_form.kind_regex") },
    { value: "module", label: t("modengine.patch_form.kind_module") },
    { value: "copy", label: t("modengine.patch_form.kind_copy") },
  ]);
  const POSITIONS = $derived([
    { value: "after", label: t("modengine.patch_form.pos_after") },
    { value: "before", label: t("modengine.patch_form.pos_before") },
    { value: "at", label: t("modengine.patch_form.pos_at") },
  ]);
  const COPY_POSITIONS = $derived([
    { value: "append", label: t("modengine.patch_form.append") },
    { value: "prepend", label: t("modengine.patch_form.prepend") },
  ]);
  const FAILURE = $derived([
    { value: "", label: t("modengine.patch_form.fail_default") },
    { value: "skip_patch", label: t("mods.patch_inspector.fail_skip_patch") },
    { value: "skip_mod", label: t("modengine.patch_form.fail_skip_mod") },
    { value: "abort", label: t("modengine.patch_form.fail_abort") },
  ]);

  /** The files a patch can name: the mod's Lua and the game's. */
  const ours = $derived(engine.tree.filter((e) => !e.folder && e.path.endsWith(".lua")).map((e) => ({ value: e.path, label: e.path })));
  const theirs = $derived((studio.files?.files ?? []).map((f) => ({ value: f.path, label: f.path })));

  // A new patch starts with its name.
  let form = $state<HTMLFormElement | null>(null);
  $effect(() => {
    void studio.draftSeq;
    if (untrack(() => studio.editing === null)) form?.querySelector<HTMLInputElement>("[data-name] input, input[data-name]")?.focus({ preventScroll: true });
  });

  /** From the name on to the code, while there is none. */
  function nameKey(e: KeyboardEvent) {
    const code = form?.querySelector<HTMLElement>(".payload-editor .cm-content");
    if (e.key !== "Enter" || d.payload.trim() || !code) return;
    e.preventDefault();
    code.focus();
  }

  const save = () => void engine.saveAll().catch(() => {});

  function close() {
    if (studio.dirty) leaving = true;
    else studio.closeDraft();
  }
</script>

{#snippet file(label: string, placeholder: string, value: string, items: ComboItem[], onchange: (v: string) => void, many = false)}
  <label class="area"><span>{label}</span><Combo {label} {placeholder} {value} {items} {many} {onchange} /></label>
{/snippet}

<form class="form" bind:this={form} aria-label={t("modengine.patch_form.patch")} onsubmit={(e) => (e.preventDefault(), save())}>
  <div class="qm-panel-body">
    <PanelSection id="patch.about" title={t("modengine.patch_form.patch")}>
      {#snippet actions()}<Button size="sm" variant="ghost" onclick={close}>{t("common.close")}</Button>{/snippet}
      <div class="grid">
        <Select label={t("modengine.patch_form.kind")} items={KINDS} bind:value={() => kind, (v) => v && studio.update({ kind: v, position: v === "copy" ? "append" : v === "module" ? "" : POSITIONS.some((p) => p.value === d.position) ? d.position : "after" })} />
        <TextField data-name onkeydown={nameKey} label={t("common.name")} placeholder={t("modengine.patch_form.what_the_patch_does")} bind:value={() => d.name, (v) => studio.update({ name: v })} />
        <TextField label={t("modengine.patch_form.id")} bind:value={() => d.id, (v) => studio.update({ id: v })} />
        <TextField label={t("modengine.patch_form.group")} placeholder={t("modengine.patch_form.optional")} bind:value={() => d.group, (v) => studio.update({ group: v })} />
      </div>
    </PanelSection>

    {#if anchored}
      <PanelSection id="patch.where" title={t("modengine.patch_form.where")}>
        <p class="target">
          <span class="qm-muted">{t("modengine.patch_form.game_file")}</span>
          <span class="mono">{d.target[0] ?? t("modengine.patch_form.pick_file")}</span>
        </p>
        <label class="area">
          <span>{kind === "regex" ? t("modengine.patch_form.expression") : t("modengine.patch_form.lines")}</span>
          <textarea
            class="mono"
            rows={Math.min(6, Math.max(2, d.pattern.split("\n").length))}
            placeholder={kind === "regex" ? t("modengine.patch_form.expression_hint") : t("modengine.patch_form.lines_hint")}
            value={d.pattern}
            oninput={(e) => studio.update({ pattern: e.currentTarget.value })}
          ></textarea>
        </label>
        <div class="grid">
          <Select label={t("modengine.patch_form.where_the_code_goes")} items={POSITIONS} bind:value={() => d.position || "after", (v) => v && studio.update({ position: v })} />
          <TextField
            label={t("modengine.patch_form.times_to_apply")}
            type="number"
            placeholder={t("modengine.patch_form.every_match")}
            value={d.times === null ? "" : String(d.times)}
            oninput={(e: Event) => {
              const v = (e.currentTarget as HTMLInputElement).value;
              studio.update({ times: v === "" ? null : Math.max(1, Math.floor(Number(v))) });
            }}
          />
          <Select label={t("modengine.patch_form.if_it_finds_nothing")} items={FAILURE} bind:value={() => d.on_failure, (v) => studio.update({ on_failure: v ?? "" })} />
          {#if kind === "pattern"}
            <Checkbox label={t("modengine.patch_form.match_the_game_s_indentation")} bind:checked={() => d.match_indent ?? false, (v) => studio.update({ match_indent: v })} />
          {/if}
        </div>

      </PanelSection>
      <PanelSection id="patch.code" title={t("modengine.patch_form.code_to_add")}>
        <div class="payload">
          {#if context.above.length}<pre class="context" aria-label={t("modengine.patch_form.game_lines_above")}>{context.above.join("\n")}</pre>{/if}
          <div class="payload-editor" style:--lines={Math.min(30, Math.max(7, d.payload.split("\n").length + 1))}>
            <CodeEditor
              text={d.payload}
              docKey={payloadKey}
              language="lua"
              label={t("modengine.patch_form.code_to_add")}
              onchange={(t) => studio.update({ payload: t })}
              onsave={save}
            />
          </div>
          {#if context.below.length}<pre class="context" aria-label={t("modengine.patch_form.game_lines_below")}>{context.below.join("\n")}</pre>{/if}
        </div>

      </PanelSection>
    {:else if kind === "module"}
      <PanelSection id="patch.where" title={t("modengine.patch_form.where")}>
        {@render file(t("modengine.patch_form.lua_file_of_the_mod"), "main.lua", d.source[0] ?? "", ours, (v) => studio.update({ source: v ? [v] : [] }))}
        {@render file(t("modengine.patch_form.load_before_game_file"), "main.lua", d.load_before, theirs, (v) => studio.update({ load_before: v }))}
      </PanelSection>
    {:else}
      <PanelSection id="patch.where" title={t("modengine.patch_form.where")}>
        {@render file(t("modengine.patch_form.game_file"), "conf.lua", d.target[0] ?? "", theirs, (v) => studio.update({ target: v ? [v] : [] }))}
        <Select label={t("modengine.patch_form.where_it_goes")} items={COPY_POSITIONS} bind:value={() => d.position || "append", (v) => v && studio.update({ position: v })} />
        {@render file(t("modengine.patch_form.files_of_the_mod_to"), t("modengine.patch_form.extra_lua_more_lua"), d.source.join(", "), ours, (v) => studio.update({ source: v.split(",").map((s) => s.trim()).filter(Boolean) }), true)}
      </PanelSection>
    {/if}

    {#if kind !== "module"}
      <PanelSection id="patch.order" title={t("modengine.patch_form.order")}>
        {#if anchored}
          <IdPicker label={t("modengine.patch_form.requires")} help={t("modengine.patch_form.requires_help")} value={d.requires} onchange={(ids) => studio.update({ requires: ids })} />
        {/if}
        <IdPicker label={t("modengine.patch_form.run_before")} help={t("modengine.patch_form.before_help")} value={d.before} onchange={(ids) => studio.update({ before: ids })} />
        <IdPicker label={t("modengine.patch_form.run_after")} help={t("modengine.patch_form.after_help")} value={d.after} onchange={(ids) => studio.update({ after: ids })} />
      </PanelSection>
    {/if}

  </div>
  <SaveBar dirty={studio.dirty} saving={studio.saving} blocked={d.id.trim() && !d.id.trim().endsWith(":") ? undefined : t("modengine.patch_form.needs_name")} onrevert={() => void studio.revert()} onremove={studio.editing ? () => (removing = true) : undefined} />
</form>

<ConfirmDialog
  bind:open={removing}
  title={t("modengine.patch_form.remove_this_patch")}
  body={t("modengine.patch_form.remove_body", { name: d.name || d.id })}
  confirmLabel={t("common.remove")}
  onconfirm={() => studio.editing && studio.remove(studio.editing)}
/>
<ConfirmDialog
  bind:open={leaving}
  title={t("modengine.patch_form.close_without_saving_2")}
  body={t("modengine.patch_form.leave_body")}
  confirmLabel={t("modengine.patch_form.close_without_saving")}
  onconfirm={() => studio.closeDraft()}
/>

<style>
  .form {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 11em), 1fr));
    gap: var(--qm-space-2) var(--qm-space-3);
    align-items: end;
  }

  .target {
    display: flex;
    gap: var(--qm-space-2);
    margin: 0;
    font-size: var(--qm-text-13);
  }

  .mono {
    font-family: var(--qm-font-mono);
  }

  .area {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-1);
    font-size: var(--qm-text-13);
  }

  textarea {
    padding: var(--qm-space-2);
    border: 1px solid var(--qm-border-strong);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-canvas);
    color: var(--qm-text);
    font-size: var(--qm-text-13);
    resize: vertical;
  }

  .payload {
    display: flex;
    flex-direction: column;
    gap: 0;
  }

  .payload-editor {
    height: calc(var(--qm-text-13) * 1.55 * var(--lines) + var(--qm-space-4));
  }

  .context {
    margin: 0;
    padding: 2px var(--qm-space-2);
    overflow-x: auto;
    border: 1px dashed var(--qm-border);
    background: var(--qm-panel);
    color: var(--qm-text-muted);
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    line-height: 1.55;
    opacity: 0.8;
  }

</style>
