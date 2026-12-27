<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { Badge, Button, Callout, TextField } from "../../components/ui";
  import { call, errorText } from "../../lib/api";
  import { commands, type ReleaseInfo, type ReleaseZip, type UnnamedFile } from "../../lib/bindings";
  import { changeLines, changelogLines, registryText, releasePageUrl } from "../../lib/engine/release";
  import { openExternal } from "../../lib/external";
  import { formatBytes } from "../../lib/saves/format";
  import { engine } from "../../lib/stores/engine.svelte";
  import { releaseDraft } from "../../lib/stores/releases.svelte";
  import { toasts } from "../../lib/stores/toasts.svelte";

  interface Props {
    folder: string;
  }

  let { folder }: Props = $props();

  let info = $state<ReleaseInfo | null>(null);
  /** What is typed here outlives a look at another tab. */
  const draft = $derived(releaseDraft(folder));
  let busy = $state(false);
  let zip = $state<ReleaseZip | null>(null);
  let packError = $state<string | null>(null);
  /** The [publish] table to be: where the mod is published and its line in the list. */
  const repo = $derived(draft.repository.trim().replace(/^https?:\/\/github\.com\//i, "").replace(/(\.git)?\/*$/i, ""));

  /** Pictures, sounds and fonts nothing of the mod names, once looked for. */
  let unnamed = $state.raw<UnnamedFile[] | null>(null);

  async function lookForUnnamed() {
    busy = true;
    try {
      if (await engine.onDisk()) unnamed = await call(commands.releaseUnnamed(folder));
    } catch {
      // call() reported it.
    } finally {
      busy = false;
    }
  }

  async function load() {
    info = await call(commands.releaseInfo(folder));
    zip = info.last_zip;
    draft.repository ||= info.repository ?? "";
  }

  /** Writes [publish] into qm.toml, saved at once: the release reads the files on disk. */
  async function publish() {
    if (!info) return;
    busy = true;
    try {
      const values = { repository: repo, asset: info.asset_name, ...(draft.summary.trim() ? { summary: draft.summary.trim() } : {}) };
      await engine.setFields("qm.toml", async () => ({ key: ["publish"], first: [] }), Object.entries(values).map(([k, value]) => ({ key: [k], value })));
      if (await engine.onDisk()) await load();
    } catch {
      // call() reported it.
    } finally {
      busy = false;
    }
  }

  $effect(() => {
    void folder;
    packError = null;
    unnamed = null;
    load().catch(() => {});
  });

  const current = $derived(info?.json_version ?? info?.toml_version ?? null);
  const mismatch = $derived(info !== null && info.json_version !== null && info.toml_version !== null && info.json_version !== info.toml_version);
  const lines = $derived(changelogLines(draft.notes));
  const releaseVersion = $derived(draft.prepared ? draft.version : (zip?.version || current || ""));
  const releaseLines = $derived(draft.prepared ? lines : (info?.changelog_lines ?? []));

  async function prepare() {
    busy = true;
    // What the last try said is answered by this one.
    toasts.clearErrors();
    try {
      if (!(await engine.onDisk())) return;
      await call(commands.releasePrepare(folder, draft.version.trim(), lines));
      draft.prepared = true;
      await Promise.all([load(), engine.load()]);
      // A zip of the version before is not this release's.
      if (zip && zip.version !== draft.version.trim()) zip = null;
      toasts.info(t("modengine.release_view.versioned", { name: info?.name ?? folder, version: draft.version.trim() }));
    } catch {
      // call() reported it.
    } finally {
      busy = false;
    }
  }

  /** Adds a line for each thing that is not as it is in the last zip. */
  async function suggest() {
    busy = true;
    try {
      if (!(await engine.onDisk())) return;
      const found = changeLines(await call(commands.releaseChanges(folder)));
      const have = new Set(lines);
      const more = found.filter((l) => !have.has(l));
      draft.notes = [...lines, ...more].join("\n");
      toasts.info(found.length === 0 ? t("modengine.release_view.same_as_zip") : t("modengine.release_view.suggested", { count: more.length }));
    } catch {
      // call() reported it.
    } finally {
      busy = false;
    }
  }

  async function pack() {
    busy = true;
    packError = null;
    try {
      if (!(await engine.onDisk())) return;
      zip = await call(commands.releasePack(folder), { expect: ["invalid_input"] });
    } catch (e) {
      packError = errorText(e);
    } finally {
      busy = false;
    }
  }

  async function copy(text: string, what: string) {
    try {
      await navigator.clipboard.writeText(text);
      toasts.info(t("modengine.release_view.copied", { what }));
    } catch {
      toasts.error(t("modengine.release_view.copy_failed"));
    }
  }
</script>

<section class="release" aria-label={t("modengine.release_view.release")}>
  {#if info}
    <ol class="steps">
      <li class="step">
        <h2 class="qm-band head">{t("modengine.release_view.1_version")}</h2>
        <p class="qm-muted">
          {mismatch
            ? t("modengine.release_view.now_mismatch", { version: current ?? t("setup.manual_install_dialog.no_version"), json: info.json_version, toml: info.toml_version })
            : t("modengine.release_view.now", { version: current ?? t("setup.manual_install_dialog.no_version") })}
        </p>
        <div class="row">
          {#each info.next as v, i (v)}
            <Button size="sm" variant={draft.version === v ? "primary" : "secondary"} onclick={() => ((draft.version = v), (draft.prepared = false))}>
              {[t("modengine.release_view.bump_fix"), t("modengine.release_view.bump_feature"), t("modengine.release_view.bump_major")][i]}: {v}
            </Button>
          {/each}
          <div class="field"><TextField label={t("modengine.release_view.new_version")} hideLabel placeholder={t("modengine.release_view.new_version")} bind:value={() => draft.version, (v) => ((draft.version = v), (draft.prepared = false))} /></div>
        </div>
      </li>

      <li class="step">
        <h2 class="qm-band head">{t("modengine.release_view.2_changelog")}</h2>
        <label class="area">
          <span>{t("modengine.release_view.what_changed_one_line_each")}</span>
          <textarea rows="4" bind:value={draft.notes} placeholder={t("modengine.release_view.what_a_player_notices_such")}></textarea>
        </label>
        <div class="row">
          <Button variant="primary" disabled={busy || draft.prepared || !draft.version.trim()} onclick={prepare}>{t("modengine.release_view.write_version_and_changelog")}</Button>
          {#if zip && !draft.prepared}<Button disabled={busy} title={t("modengine.release_view.suggest_title", { version: zip.version || zip.name })} onclick={suggest}>{t("modengine.release_view.suggest")}</Button>{/if}
          {#if draft.prepared}<Badge tone="ok">{t("modengine.release_view.written")}</Badge>{/if}
        </div>
      </li>

      <li class="step">
        <h2 class="qm-band head">{t("modengine.release_view.3_check_and_pack")}</h2>
        <p class="qm-muted">{t("modengine.release_view.zip_text", { folder })}</p>
        <div class="row">
          <Button variant="primary" disabled={busy} aria-busy={busy} onclick={pack}>{t("modengine.release_view.check_and_pack")}</Button>
          <Button variant="ghost" onclick={() => call(commands.releaseReveal(folder)).catch(() => {})}>{t("components.report_issue_dialog.open_folder")}</Button>
        </div>
        <div class="row">
          <Button size="sm" variant="ghost" disabled={busy} title={t("modengine.release_view.unnamed_title")} onclick={lookForUnnamed}>{t("modengine.release_view.unnamed")}</Button>
          {#if unnamed?.length === 0}<span class="qm-muted">{t("modengine.release_view.unnamed_none")}</span>{/if}
        </div>
        {#if unnamed && unnamed.length > 0}
          <p class="qm-muted">{t("modengine.release_view.unnamed_found", { count: unnamed.length, size: formatBytes(unnamed.reduce((n, f) => n + f.size_bytes, 0)) })}</p>
          <ul class="unnamed">
            {#each unnamed as f (f.path)}<li><button type="button" class="qm-link" title={f.path} onclick={() => engine.openSprite(f.path)} disabled={!/\.(png|jpe?g|bmp)$/i.test(f.path)}>{f.path}</button> <span class="qm-muted">{formatBytes(f.size_bytes)}</span></li>{/each}
          </ul>
        {/if}
        {#if packError}<Callout tone="danger" title={t("modengine.release_view.not_packed")}>{packError}</Callout>{/if}
        {#if zip}
          <dl class="zip">
            <dt>{t("modengine.release_view.zip")}</dt><dd class="mono">{zip.version ? `${zip.name} (${zip.version})` : zip.name}, {formatBytes(zip.size_bytes)}</dd>
            <dt>{t("modengine.release_view.sha_256")}</dt><dd class="mono sha">{zip.sha256}</dd>
          </dl>
        {/if}
      </li>

      <li class="step">
        <h2 class="qm-band head">{t("modengine.release_view.4_publish")}</h2>
        {#if info.repository}
          <p class="qm-muted">{t("modengine.release_view.github_text", { repo: info.repository })}</p>
          <div class="row">
            <Button
              variant="primary"
              disabled={!zip || !releaseVersion}
              onclick={() => info?.repository && openExternal(releasePageUrl(info.repository, releaseVersion, info.name, releaseLines))}
            >
              {t("modengine.release_view.open_new_release_page")}
            </Button>
          </div>
        {/if}
        {#if !info.has_publish}
          <p class="qm-muted">{t("modengine.release_view.listed_with")}</p>
          <div class="fields">
            <TextField label={t("modengine.release_view.repository")} placeholder={t("modengine.common.such_as", { example: "your-name/your-repo" })} spellcheck="false" bind:value={draft.repository} />
            <TextField label={t("modengine.release_view.summary")} maxlength={200} bind:value={draft.summary} />
          </div>
          <div class="row">
            <Button disabled={busy || !/^[\w.-]+\/[\w.-]+$/.test(repo)} aria-busy={busy} onclick={publish}>{t("modengine.release_view.put_in_qm_toml")}</Button>
          </div>
        {/if}
        {#if info.has_publish || info.repository}
          {@const reg = registryText(info.repository ?? repo)}
          <p class="qm-muted">{t("modengine.release_view.register_text", { file: reg.file })}</p>
          <pre class="snippet">{reg.text}</pre>
          <Button size="sm" variant="ghost" onclick={() => copy(reg.text, t("modengine.release_view.registry_line"))}>{t("common.copy")}</Button>
        {/if}
        {#if !info.has_readme}<p class="warn">{t("modengine.release_view.the_mod_has_no_readme")}</p>{/if}
      </li>
    </ol>
  {/if}
</section>

<style>
  .release {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: var(--qm-space-3);
    container-type: inline-size;
  }

  .steps {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, calc(var(--qm-text-13) * 34)), 1fr));
    align-items: start;
    gap: var(--qm-space-3);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .unnamed {
    max-height: 12em;
    margin: 0;
    padding: 0;
    overflow: auto;
    list-style: none;
    overflow-wrap: anywhere;
  }

  .step {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: var(--qm-space-2);
    min-width: 0;
    padding-bottom: var(--qm-space-3);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-md);
    background: var(--qm-canvas);
  }

  .step > :global(:not(.qm-band)) {
    margin-inline: var(--qm-space-3);
  }

  .step > :global(button) {
    align-self: flex-start;
  }

  .head {
    margin: 0;
    font-size: var(--qm-text-13);
    font-weight: 600;
  }

  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 14em), 1fr));
    gap: var(--qm-space-2) var(--qm-space-3);
  }

  .step p {
    font-size: var(--qm-text-13);
    margin-block: 0;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .field {
    width: calc(var(--qm-text-13) * 12.3);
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
    font: inherit;
    font-size: var(--qm-text-13);
    resize: vertical;
  }

  .zip {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: var(--qm-space-1) var(--qm-space-3);
    margin: 0;
    font-size: var(--qm-text-13);
  }

  .zip dd {
    margin: 0;
  }

  .mono,
  .snippet {
    font-family: var(--qm-font-mono);
  }

  .sha {
    overflow-wrap: anywhere;
  }

  .snippet {
    margin: 0;
    padding: var(--qm-space-2);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-sm);
    background: var(--qm-panel);
    font-size: var(--qm-text-12);
    white-space: pre-wrap;
  }

  .warn {
    color: var(--qm-warn);
  }
</style>
