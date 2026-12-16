<script lang="ts">
  import { t } from "../../lib/i18n.svelte";
  import { Badge, Button, Callout, TextField } from "../../components/ui";
  import { call, errorText } from "../../lib/api";
  import { commands, type ReleaseInfo, type ReleaseZip } from "../../lib/bindings";
  import { changelogLines, publishSnippet, registryText, releasePageUrl } from "../../lib/engine/release";
  import { openExternal } from "../../lib/external";
  import { formatBytes } from "../../lib/saves/format";
  import { toasts } from "../../lib/stores/toasts.svelte";

  interface Props {
    folder: string;
  }

  let { folder }: Props = $props();

  let info = $state<ReleaseInfo | null>(null);
  let version = $state("");
  let notes = $state("");
  let prepared = $state(false);
  let busy = $state(false);
  let zip = $state<ReleaseZip | null>(null);
  let packError = $state<string | null>(null);

  async function load() {
    info = await call(commands.releaseInfo(folder));
    zip = info.last_zip;
  }

  $effect(() => {
    void folder;
    prepared = false;
    version = "";
    notes = "";
    packError = null;
    load().catch(() => {});
  });

  const current = $derived(info?.json_version ?? info?.toml_version ?? null);
  const mismatch = $derived(info !== null && info.json_version !== null && info.toml_version !== null && info.json_version !== info.toml_version);
  const lines = $derived(changelogLines(notes));
  const releaseVersion = $derived(prepared ? version : (zip?.version || current || ""));
  const releaseLines = $derived(prepared ? lines : (info?.changelog_lines ?? []));

  async function prepare() {
    busy = true;
    try {
      await call(commands.releasePrepare(folder, version.trim(), lines));
      prepared = true;
      await load();
      // A zip of the version before is not this release's.
      if (zip && zip.version !== version.trim()) zip = null;
      toasts.info(t("modengine.release_view.versioned", { name: info?.name ?? folder, version: version.trim() }));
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
        <h2 class="qm-stencil head">{t("modengine.release_view.1_version")}</h2>
        <p class="qm-muted">
          {mismatch
            ? t("modengine.release_view.now_mismatch", { version: current ?? t("setup.manual_install_dialog.no_version"), json: info.json_version, toml: info.toml_version })
            : t("modengine.release_view.now", { version: current ?? t("setup.manual_install_dialog.no_version") })}
        </p>
        <div class="row">
          {#each info.next as v, i (v)}
            <Button size="sm" variant={version === v ? "primary" : "secondary"} onclick={() => (version = v)}>
              {[t("modengine.release_view.bump_fix"), t("modengine.release_view.bump_feature"), t("modengine.release_view.bump_major")][i]}: {v}
            </Button>
          {/each}
          <div class="field"><TextField label={t("modengine.release_view.new_version")} hideLabel placeholder={t("modengine.release_view.new_version")} bind:value={version} /></div>
        </div>
      </li>

      <li class="step">
        <h2 class="qm-stencil head">{t("modengine.release_view.2_changelog")}</h2>
        <label class="area">
          <span>{t("modengine.release_view.what_changed_one_line_each")}</span>
          <textarea rows="4" bind:value={notes} placeholder={t("modengine.release_view.what_a_player_notices_such")}></textarea>
        </label>
        <div class="row">
          <Button variant="primary" disabled={busy || !version.trim()} onclick={prepare}>{t("modengine.release_view.write_version_and_changelog")}</Button>
          {#if prepared}<Badge tone="ok">{t("modengine.release_view.written")}</Badge>{/if}
        </div>
      </li>

      <li class="step">
        <h2 class="qm-stencil head">{t("modengine.release_view.3_check_and_pack")}</h2>
        <p class="qm-muted">{t("modengine.release_view.zip_text", { folder })}</p>
        <div class="row">
          <Button variant="primary" disabled={busy} aria-busy={busy} onclick={pack}>{t("modengine.release_view.check_and_pack")}</Button>
          <Button variant="ghost" onclick={() => call(commands.releaseReveal(folder)).catch(() => {})}>{t("components.report_issue_dialog.open_folder")}</Button>
        </div>
        {#if packError}<Callout tone="danger" title={t("modengine.release_view.not_packed")}>{packError}</Callout>{/if}
        {#if zip}
          <dl class="zip">
            <dt>{t("modengine.release_view.zip")}</dt><dd class="mono">{zip.version ? `${zip.name} (${zip.version})` : zip.name}, {formatBytes(zip.size_bytes)}</dd>
            <dt>{t("modengine.release_view.sha_256")}</dt><dd class="mono sha">{zip.sha256}</dd>
          </dl>
        {/if}
      </li>

      <li class="step">
        <h2 class="qm-stencil head">{t("modengine.release_view.4_publish")}</h2>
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
        {:else}
          <Callout tone="info" title={t("modengine.release_view.no_repository")}>{t("modengine.release_view.add_repository_to_the_publish")}</Callout>
        {/if}
        {#if !info.has_publish}
          <p class="qm-muted">{t("modengine.release_view.to_be_listed_on_the")}</p>
          <pre class="snippet">{publishSnippet(info.repository ?? "", info.asset_name)}</pre>
          <Button size="sm" variant="ghost" onclick={() => copy(publishSnippet(info?.repository ?? "", info?.asset_name ?? ""), t("modengine.release_view.publish_table"))}>{t("common.copy")}</Button>
          {@const reg = registryText(info.repository ?? "")}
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
    padding-right: var(--qm-space-2);
  }

  .steps {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-5);
    max-width: calc(var(--qm-detail-w) * 1.4);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .step {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
  }

  .head {
    margin: 0;
    font-size: var(--qm-text-14);
  }

  .step p {
    margin: 0;
    font-size: var(--qm-text-13);
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .field {
    width: 10rem;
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
