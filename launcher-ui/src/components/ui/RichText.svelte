<!--
  A translated message that keeps a little markup: <b>, <code> and <kbd> in the message text are
  drawn as those elements (their content as plain text), so a sentence with a bold word or a file
  name stays one message a translator can reorder. Nothing else in the message is read as markup.
-->
<script lang="ts" module>
  export interface Part {
    tag: "" | "b" | "code" | "kbd";
    text: string;
  }

  /** Splits a message into plain text and <b>/<code>/<kbd> parts. */
  export function parts(message: string): Part[] {
    const out: Part[] = [];
    const re = /<(b|code|kbd)>([\s\S]*?)<\/\1>/g;
    let last = 0;
    for (const m of message.matchAll(re)) {
      if (m.index > last) out.push({ tag: "", text: message.slice(last, m.index) });
      out.push({ tag: m[1] as Part["tag"], text: m[2] });
      last = m.index + m[0].length;
    }
    if (last < message.length) out.push({ tag: "", text: message.slice(last) });
    return out;
  }
</script>

<script lang="ts">
  import { t, type Args } from "../../lib/i18n.svelte";

  let { key, args }: { key: string; args?: Args } = $props();
</script>

{#each parts(t(key, args)) as p, i (i)}{#if p.tag === "b"}<strong>{p.text}</strong>{:else if p.tag === "code"}<code>{p.text}</code>{:else if p.tag === "kbd"}<kbd>{p.text}</kbd>{:else}{p.text}{/if}{/each}

<style>
  /* As the screens style inline code; a parent's scoped styles do not reach these elements. */
  code,
  kbd {
    font-family: var(--qm-font-mono);
    font-size: var(--qm-text-12);
    overflow-wrap: anywhere;
  }
</style>
