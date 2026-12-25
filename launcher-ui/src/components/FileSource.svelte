<script lang="ts" module>
  /** One version of the file: the game's (`vanilla`) or a mod's. */
  export interface ViewSource {
    source: string;
    path: string;
    label: string;
  }
</script>

<script lang="ts">
  import { qm, t } from "../lib/i18n.svelte";
  import { call, errorText } from "../lib/api";
  import { commands, type FileView } from "../lib/bindings";
  import { formatBytes } from "../lib/saves/format";
  import LuaCode from "../screens/mods/patches/LuaCode.svelte";
  import { Skeleton } from "./ui";

  interface Props {
    file: ViewSource;
  }

  let { file }: Props = $props();

  type Entry = { status: "loading" } | { status: "ready"; data: FileView } | { status: "error"; message: string };
  let entry = $state<Entry>({ status: "loading" });
  const source = $derived(file.source);
  const path = $derived(file.path);
  const name = $derived(`${file.label}: ${path}`);

  $effect(() => {
    let stale = false;
    entry = { status: "loading" };
    call(commands.fileView(source, path), { expect: ["not_found", "invalid_input"] }).then(
      (data) => !stale && (entry = { status: "ready", data }),
      (e: unknown) => !stale && (entry = { status: "error", message: errorText(e) }),
    );
    return () => {
      stale = true;
    };
  });

  /** Written text (a readme, notes): its lines wrap. Code and data keep their lines. */
  const isProse = (p: string) => /\.(md|txt)$/i.test(p);
</script>

<p class="qm-muted path">{name}{entry.status === "ready" ? `, ${formatBytes(entry.data.size_bytes)}` : ""}</p>
{#if entry.status === "loading"}
  <div aria-busy="true" aria-label={t("components.file_view_dialog.loading_the_file")}><Skeleton lines={5} /></div>
{:else if entry.status === "error"}
  <p class="missing" role="note">{qm(entry.message)}</p>
{:else if entry.data.kind === "text"}
  <div class="code">
    {#if path.toLowerCase().endsWith(".lua")}
      <LuaCode code={entry.data.text ?? ""} label={name} />
    {:else}
      <pre class={{ prose: isProse(path) }} aria-label={name}>{entry.data.text ?? ""}</pre>
    {/if}
  </div>
{:else if entry.data.kind === "image" && entry.data.data_url}
  <div class="image"><img src={entry.data.data_url} alt={name} /></div>
{:else if entry.data.kind === "audio" && entry.data.data_url}
  <audio controls src={entry.data.data_url} aria-label={name}></audio>
{:else}
  <p class="missing" role="note">{t("components.file_view_dialog.the_launcher_cannot_show_this")}</p>
{/if}

<style>
  .path {
    margin: 0;
    font-size: var(--qm-text-12);
    overflow-wrap: anywhere;
  }

  .missing {
    margin: 0;
    font-size: var(--qm-text-13);
  }

  .code {
    max-height: 60vh;
    padding: var(--qm-space-2) var(--qm-space-3);
    background: var(--qm-code);
    overflow: auto;
  }

  .code pre {
    margin: 0;
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    white-space: pre;
  }

  .code pre.prose {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  /* Game art is small pixel art: shown larger, with hard pixels, on a neutral ground. */
  .image {
    display: grid;
    place-items: center;
    max-height: 60vh;
    padding: var(--qm-space-4);
    background: var(--qm-raised);
    overflow: auto;
  }

  .image img {
    min-width: min(100%, 96px);
    max-width: 100%;
    image-rendering: pixelated;
  }

  audio {
    width: 100%;
  }
</style>
