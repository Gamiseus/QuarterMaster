<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Badge, StencilHeading } from "../../../components/ui";
  import type { IntegrityVerifyResult, SecurityCapability, SecurityScanReport } from "../../../lib/bindings";

  interface Props {
    report: SecurityScanReport;
    integrity: IntegrityVerifyResult;
  }

  let { report, integrity }: Props = $props();

  const CAPABILITY: Record<SecurityCapability, string> = $derived({
    process_execution: t("mods.security_tab.cap_process"),
    native_ffi: t("mods.security_tab.cap_native"),
    network_access: t("mods.security_tab.cap_network"),
    raw_filesystem_io: t("mods.security_tab.cap_files"),
    dynamic_code_execution: t("mods.security_tab.cap_dynamic"),
  });
  const SEVERITY: Record<string, string> = $derived({
    high: t("mods.security_tab.severity_high"),
    medium: t("mods.security_tab.severity_medium"),
    low: t("mods.security_tab.severity_low"),
  });

  const tone = (severity: string) => (severity === "high" ? "danger" : severity === "medium" ? "warn" : "neutral");
  const sentence = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
  const changed = $derived([
    { label: t("mods.security_tab.modified"), files: integrity.modified },
    { label: t("mods.security_tab.missing"), files: integrity.missing },
    { label: t("mods.security_tab.untracked"), files: integrity.untracked },
  ].filter((g) => g.files.length > 0));
</script>

<div class="security">
  <section>
    <StencilHeading level={3}>{t("mods.security_tab.static_scan")}</StencilHeading>
    <p class="qm-muted">{t("mods.security_tab.quartermaster_reads_the_mod_s")}</p>
    {#if report.has_high_risk}
      <p><Badge tone="danger">{t("mods.security_tab.high_risk")}</Badge> {t("mods.security_tab.high_risk_text")}</p>
    {/if}
    {#if report.capabilities.length === 0}
      <p class="qm-muted">{t("mods.security_tab.no_risky_capabilities_found")}</p>
    {:else}
      <ul class="list">
        {#each report.capabilities as cap (cap)}
          <li>{CAPABILITY[cap] ?? cap}</li>
        {/each}
      </ul>
    {/if}
  </section>

  {#if report.findings.length > 0}
    <section>
      <StencilHeading level={3}>{t("mods.security_tab.findings")}</StencilHeading>
      <ul class="findings">
        {#each report.findings as f, i (i)}
          <li>
            <div class="where">
              <Badge tone={tone(f.severity)}>{SEVERITY[f.severity] ?? sentence(f.severity)}</Badge>
              <code>{f.file}:{f.line}</code>
            </div>
            <pre>{f.snippet || f.pattern}</pre>
          </li>
        {/each}
      </ul>
    </section>
  {/if}

  <section>
    <StencilHeading level={3}>{t("mods.security_tab.integrity")}</StencilHeading>
    <p class="qm-muted">{t("mods.security_tab.checks_that_the_mod_s")}</p>
    {#if integrity.is_pristine}
      <p class="qm-muted">{t("mods.security_tab.files_match_the_installed_version")}</p>
    {:else}
      {#each changed as group (group.label)}
        <p>{t("mods.security_tab.group_count", { label: group.label, count: group.files.length })}</p>
        <ul class="list files">
          {#each group.files as file (file)}
            <li><code>{file}</code></li>
          {/each}
        </ul>
      {/each}
    {/if}
  </section>
</div>

<style>
  /* The sections sit side by side when the panel is wide. */
  .security {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, calc(var(--qm-text-13) * 26)), 1fr));
    gap: var(--qm-space-4) var(--qm-space-6);
    align-items: start;
  }

  .security section {
    min-width: 0;
  }

  section {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
  }

  p {
    margin: 0;
  }

  .list {
    margin: 0;
    padding-left: var(--qm-space-5);
  }

  .findings {
    display: flex;
    flex-direction: column;
    gap: var(--qm-space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .where {
    display: flex;
    align-items: center;
    gap: var(--qm-space-2);
  }

  code,
  pre {
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    overflow-wrap: anywhere;
  }

  pre {
    margin: var(--qm-space-1) 0 0;
    padding: var(--qm-space-2);
    overflow-x: auto;
    border-radius: var(--qm-radius-sm);
    background: var(--qm-canvas);
    white-space: pre-wrap;
  }
</style>
