<script lang="ts">
  // Every key of QM Engine, by where it works.
  import { t } from "../../lib/i18n.svelte";
  import { Button, Dialog, Kbd } from "../../components/ui";

  let { open = $bindable(false) }: { open: boolean } = $props();

  const groups = $derived([
    {
      name: t("modengine.keys.everywhere"),
      keys: [
        ["Ctrl+P", t("modengine.frame.find")],
        ["Ctrl+Shift+F", t("modengine.search.find")],
        ["Alt+Left, Right", t("modengine.keys.back_forward")],
        ["Ctrl+N", t("modengine.frame.new")],
        ["Ctrl+S", t("common.save")],
        ["Ctrl+Shift+S", t("modengine.editor_pane.save_all")],
        ["Ctrl+Z", t("common.undo")],
        ["Ctrl+Y", t("common.redo")],
        ["F5", t("modengine.mod_engine_screen.test_in_game")],
        ["Ctrl+F5", t("modengine.live.send")],
        ["F7", t("modengine.mod_engine_screen.check")],
        ["Shift+F5", t("modengine.live.end")],
        ["F8", t("modengine.keys.next_problem")],
        ["F1", t("modengine.keys.keys")],
      ],
    },
    {
      name: t("modengine.keys.panes"),
      keys: [
        ["Ctrl+Shift+O", t("modengine.keys.find_in_outline")],
        ["Ctrl+Shift+E", t("modengine.keys.find_in_files")],
        ["Ctrl+Shift+I", t("modengine.keys.to_inspector")],
        ["Esc, Tab", t("modengine.keys.out_of_text")],
        ["Ctrl+J", t("modengine.editor_pane.problems")],
        ["Ctrl+Tab", t("modengine.keys.next_tab")],
        ["Ctrl+W", t("modengine.keys.close_tab")],
      ],
    },
    {
      name: t("modengine.keys.lists"),
      keys: [
        ["Up, Down", t("modengine.keys.along")],
        ["Left, Right", t("modengine.keys.fold")],
        ["Enter", t("common.open")],
        ["F2", t("common.rename")],
        ["Del", t("common.delete")],
        ["Ctrl+C, Ctrl+V", t("modengine.keys.values_over")],
      ],
    },
    {
      name: t("modengine.keys.values"),
      keys: [
        ["Up, Down", t("modengine.keys.by_one")],
        ["Shift+Up, Down", t("modengine.keys.by_ten")],
        ["Enter", t("modengine.keys.take_value")],
      ],
    },
    {
      name: t("modengine.keys.table"),
      keys: [
        ["Up, Down, Left, Right", t("modengine.keys.cells")],
        ["Enter, F2", t("modengine.keys.write")],
        ["Shift+Up, Down", t("modengine.keys.more_rows")],
        ["Ctrl+A", t("modengine.keys.all_rows")],
        ["Ctrl+C, Ctrl+V", t("modengine.keys.cell_over")],
        ["Ctrl+D", t("modengine.table.fill")],
        ["Del", t("modengine.table.clear")],
      ],
    },
    {
      name: t("modengine.keys.text"),
      keys: [
        ["Enter", t("modengine.keys.patch_line")],
        ["F12, Ctrl+Click", t("modengine.keys.go_to_name")],
        ["Ctrl+F", t("modengine.keys.find_in_file")],
        ["Ctrl+Space", t("modengine.keys.complete")],
        ["Ctrl+Enter", t("modengine.live.run_lines")],
        ["Alt+Up, Down", t("modengine.keys.move_line")],
        ["Ctrl+/", t("modengine.keys.comment")],
      ],
    },
    {
      name: t("modengine.keys.drawings"),
      keys: [
        ["+, -", t("modengine.keys.zoom")],
        ["0", t("modengine.keys.fit")],
        ["Up, Down, Left, Right", t("modengine.keys.nudge")],
      ],
    },
  ]);
</script>

<Dialog bind:open title={t("modengine.keys.keys")} size="xl">
  <div class="all"><div class="keys">
    {#each groups as g (g.name)}
      <section>
        <h3 class="qm-band">{g.name}</h3>
        <dl>
          {#each g.keys as [key, does] (key)}<dt>{does}</dt><dd><Kbd>{key}</Kbd></dd>{/each}
        </dl>
      </section>
    {/each}
  </div>
  </div>
  {#snippet footer()}<Button onclick={() => (open = false)}>{t("common.close")}</Button>{/snippet}
</Dialog>

<style>
  .keys {
    columns: 22em auto;
    column-gap: var(--qm-space-3);
  }

  section {
    break-inside: avoid;
    margin-bottom: var(--qm-space-3);
    border: 1px solid var(--qm-border);
    border-radius: var(--qm-radius-md);
    background: var(--qm-canvas);
  }

  h3 {
    margin: 0;
    font-size: var(--qm-text-13);
  }

  .all {
    min-height: 0;
    overflow: auto;
  }

  dl {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: var(--qm-space-1) var(--qm-space-3);
    margin: 0;
    padding: var(--qm-space-2) var(--qm-space-3);
    font-size: var(--qm-text-13);
  }

  dd {
    margin: 0;
    text-align: right;
  }
</style>
