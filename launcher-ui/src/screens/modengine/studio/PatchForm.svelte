<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import CodeEditor from "../../../components/CodeEditor.svelte";
  import { Button, Checkbox, ConfirmDialog, Select, TextField } from "../../../components/ui";
  import type { PatchDraft, StudioPatchKind } from "../../../lib/bindings";
  import { payloadContext } from "../../../lib/engine/studio";
  import { studio } from "../../../lib/stores/studio.svelte";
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

  function close() {
    if (studio.dirty) leaving = true;
    else studio.closeDraft();
  }
</script>

<form class="form" aria-label={t("modengine.patch_form.patch")} onsubmit={(e) => (e.preventDefault(), void studio.save())}>
  <div class="grid">
    <Select label={t("modengine.patch_form.kind")} items={KINDS} bind:value={() => kind, (v) => v && studio.update({ kind: v })} />
    <TextField label={t("common.name")} placeholder={t("modengine.patch_form.what_the_patch_does")} bind:value={() => d.name, (v) => studio.update({ name: v })} />
    <TextField label={t("modengine.patch_form.id")} bind:value={() => d.id, (v) => studio.update({ id: v })} />
    <TextField label={t("modengine.patch_form.group")} placeholder={t("modengine.patch_form.optional")} bind:value={() => d.group, (v) => studio.update({ group: v })} />
  </div>

  {#if anchored}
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

    <div class="payload">
      <span class="label">{t("modengine.patch_form.code_to_add")}</span>
      {#if context.above.length}<pre class="context" aria-label={t("modengine.patch_form.game_lines_above")}>{context.above.join("\n")}</pre>{/if}
      <div class="payload-editor">
        <CodeEditor
          text={d.payload}
          docKey={payloadKey}
          language="lua"
          label={t("modengine.patch_form.code_to_add")}
          onchange={(t) => studio.update({ payload: t })}
          onsave={() => void studio.save()}
        />
      </div>
      {#if context.below.length}<pre class="context" aria-label={t("modengine.patch_form.game_lines_below")}>{context.below.join("\n")}</pre>{/if}
    </div>

    <IdPicker
      label={t("modengine.patch_form.requires")}
      help={t("modengine.patch_form.requires_help")}
      value={d.requires}
      onchange={(ids) => studio.update({ requires: ids })}
    />
  {:else if kind === "module"}
    <TextField label={t("modengine.patch_form.lua_file_of_the_mod")} placeholder="main.lua" value={d.source[0] ?? ""} oninput={(e: Event) => studio.update({ source: [(e.currentTarget as HTMLInputElement).value] })} />
    <TextField label={t("modengine.patch_form.load_before_game_file")} placeholder="main.lua" bind:value={() => d.load_before, (v) => studio.update({ load_before: v })} />
  {:else}
    <TextField label={t("modengine.patch_form.game_file")} placeholder="conf.lua" value={d.target[0] ?? ""} oninput={(e: Event) => studio.update({ target: [(e.currentTarget as HTMLInputElement).value] })} />
    <Select label={t("modengine.patch_form.where_it_goes")} items={COPY_POSITIONS} bind:value={() => d.position || "append", (v) => v && studio.update({ position: v })} />
    <TextField
      label={t("modengine.patch_form.files_of_the_mod_to")}
      placeholder={t("modengine.patch_form.extra_lua_more_lua")}
      value={d.source.join(", ")}
      oninput={(e: Event) =>
        studio.update({
          source: (e.currentTarget as HTMLInputElement).value
            .split(",")
            .map((s) => s.trim())
            .filter(Boolean),
        })}
    />
  {/if}

  {#if kind !== "module"}
    <IdPicker label={t("modengine.patch_form.run_before")} help={t("modengine.patch_form.before_help")} value={d.before} onchange={(ids) => studio.update({ before: ids })} />
    <IdPicker label={t("modengine.patch_form.run_after")} help={t("modengine.patch_form.after_help")} value={d.after} onchange={(ids) => studio.update({ after: ids })} />
  {/if}

  <div class="actions">
    {#if studio.editing}
      <Button variant="ghost" onclick={() => (removing = true)}>{t("common.remove")}</Button>
    {/if}
    <span class="spacer"></span>
    <Button variant="ghost" onclick={close}>{t("common.close")}</Button>
    <Button variant="primary" type="submit" disabled={studio.saving || !d.id.trim()} aria-busy={studio.saving}>
      {studio.editing ? t("common.save") : t("modengine.patch_form.add")}
    </Button>
  </div>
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
    flex-direction: column;
    gap: var(--qm-space-3);
    min-height: 0;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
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

  .label {
    margin-bottom: var(--qm-space-1);
    font-size: var(--qm-text-13);
  }

  .payload-editor {
    height: calc(var(--qm-row-h) * 5);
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

  .actions {
    display: flex;
    gap: var(--qm-space-2);
    align-items: center;
  }

  .spacer {
    flex: 1;
  }
</style>
