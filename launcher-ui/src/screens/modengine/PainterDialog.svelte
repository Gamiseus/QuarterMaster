<script lang="ts">
  // The program pictures or drawings open in: asked for with the first one, and whenever a plugin lets it be changed.
  import { untrack } from "svelte";
  import { call } from "../../lib/api";
  import { commands, type PaintKind } from "../../lib/bindings";
  import { t } from "../../lib/i18n.svelte";
  import { plugins } from "../../lib/stores/plugins.svelte";
  import { Button, Dialog, RadioGroup } from "../../components/ui";

  /** What stands for the one Windows has. */
  const WINDOWS = "";

  const open = $derived(plugins.picking !== null);
  let path = $state(WINDOWS);
  /** One that was looked for by hand. */
  let own = $state<string | null>(null);
  let error = $state<string | null>(null);

  /** It stays while the window closes. */
  let kind = $state<PaintKind>("picture");
  const programs = $derived(plugins.painters?.[kind]);
  const found = $derived(programs?.found ?? []);
  const picked = $derived(programs?.picked ?? null);
  const words = $derived(
    kind === "drawing"
      ? { title: t("modengine.painter.draw_title"), text: t("modengine.painter.draw_text"), windows: t("modengine.painter.draw_windows"), windowsText: t("modengine.painter.draw_windows_text") }
      : { title: t("modengine.painter.title"), text: t("modengine.painter.text"), windows: t("modengine.painter.windows"), windowsText: t("modengine.painter.windows_text") },
  );
  const items = $derived.by(() => {
    const list = found.map((p) => ({ value: p.path, label: p.name, description: p.path }));
    if (picked && !list.some((x) => x.value === picked.path)) list.push({ value: picked.path, label: picked.name, description: picked.path });
    if (own && !list.some((x) => x.value === own)) list.push({ value: own, label: own.replace(/^.*[\\/]|\.exe$/gi, ""), description: own });
    return [...list, { value: WINDOWS, label: words.windows, description: words.windowsText }];
  });

  $effect(() => {
    if (!open) return;
    untrack(() => {
      kind = plugins.picking?.kind ?? "picture";
      own = error = null;
      path = picked?.path ?? (programs?.unasked ? found[0]?.path : undefined) ?? WINDOWS;
    });
  });

  async function browse() {
    const paths = await call(commands.pathsPick({ folders: false, multiple: false, filter: { name: t("modengine.painter.programs"), extensions: ["exe"] } })).catch(() => []);
    if (paths[0]) own = path = paths[0];
  }

  async function use() {
    try {
      await plugins.pick(path === WINDOWS ? null : path);
    } catch (e) {
      error = e instanceof Error ? e.message : String(e);
    }
  }
</script>

<Dialog bind:open={() => open, (v) => !v && (plugins.picking = null)} title={words.title} description={words.text}>
  <RadioGroup label={words.title} hideLabel bind:value={path} {items} />
  <div><Button size="sm" onclick={() => void browse()}>{t("modengine.painter.other")}</Button></div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  {#snippet footer()}
    <Button onclick={() => (plugins.picking = null)}>{t("common.cancel")}</Button>
    <Button variant="primary" onclick={() => void use()}>{t("modengine.painter.use")}</Button>
  {/snippet}
</Dialog>

<style>
  .error {
    margin: 0;
    color: var(--qm-danger);
  }
</style>
