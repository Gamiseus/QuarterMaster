<script lang="ts">
  import { t } from "../../../lib/i18n.svelte";
  import { Button, FieldRow } from "../../../components/ui";
  import { call } from "../../../lib/api";
  import { commands } from "../../../lib/bindings";
  import { MOD_COLOURS } from "../../../lib/patches/colors";
  import { app } from "../../../lib/stores/app.svelte";
  import { modColours } from "../../../lib/stores/modcolours.svelte";

  interface Props {
    modId: string;
    modName: string;
  }

  let { modId, modName }: Props = $props();

  /** The colour picked for this mod; null while the launcher picks one. */
  const picked = $derived(app.settings?.mod_colors?.[modId] ?? null);
  const shown = $derived(modColours([modId]).get(modId) ?? 1);
  let busy = $state(false);

  async function set(colour: number | null) {
    if (busy || colour === picked) return;
    busy = true;
    try {
      app.setSettings(await call(commands.modColorSet(modId, colour)));
    } catch {
      // call() showed the error.
    } finally {
      busy = false;
    }
  }
</script>

<FieldRow label={t("mods.mod_colour_field.colour_in_the_patch_views")} help={picked === null ? t("mods.mod_colour_field.auto") : t("mods.mod_colour_field.chosen")}>
  <span class="swatches" role="group" aria-label={t("mods.mod_colour_field.label", { name: modName })} data-testid="mod-colour">
    {#each Array.from({ length: MOD_COLOURS }, (_, i) => i + 1) as n (n)}
      <button
        type="button"
        class={["swatch", `qm-attr-${n}`, { on: shown === n }]}
        aria-label={t("mods.mod_colour_field.colour_n", { n })}
        aria-pressed={shown === n}
        disabled={busy}
        onclick={() => set(n)}
      ></button>
    {/each}
    <Button size="sm" disabled={busy || picked === null} onclick={() => set(null)}>{t("mods.mod_colour_field.automatic")}</Button>
  </span>
</FieldRow>

<style>

  .swatches {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--qm-space-2);
  }

  .swatch {
    width: calc(var(--qm-text-13) * 1.25);
    height: calc(var(--qm-text-13) * 1.25);
    padding: 0;
    border: 0;
    border-radius: 1px;
    background: var(--attr);
  }

  .swatch.on {
    outline: 2px solid var(--qm-text);
    outline-offset: 2px;
  }
</style>
