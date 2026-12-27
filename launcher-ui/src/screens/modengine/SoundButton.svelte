<script lang="ts">
  // Plays a sound of the mod or the game, by its file or its name; again stops it.
  import { t } from "../../lib/i18n.svelte";
  import { call } from "../../lib/api";
  import { commands } from "../../lib/bindings";
  import { IconClose, IconLaunch } from "../../components/icons";
  import { IconButton } from "../../components/ui";
  import { engine } from "../../lib/stores/engine.svelte";

  interface Props {
    name: string;
    /** Of a set of the game's, how many there are: each press plays another. */
    count?: number;
    title?: string;
  }

  let { name, count = 1, title }: Props = $props();

  let audio = $state.raw<HTMLAudioElement | null>(null);
  /** Which press is the last one: a sound still loading for an earlier one stays silent. */
  let turn = 0;

  $effect(() => {
    void name;
    return stop;
  });

  function stop() {
    turn++;
    audio?.pause();
    audio = null;
  }

  async function play() {
    if (audio) return stop();
    const folder = engine.folder;
    if (!folder) return;
    const mine = ++turn;
    const url = await call(commands.engineSound(folder, count > 1 ? `${name}${1 + Math.floor(Math.random() * count)}` : name));
    if (mine !== turn) return;
    audio = new Audio(url);
    audio.onended = () => (audio = null);
    await audio.play();
  }
</script>

<IconButton class="undo" icon={audio ? IconClose : IconLaunch} disabled={!name} label={audio ? t("modengine.sound.stop") : (title ?? t("modengine.sound.play"))} onclick={() => void play().catch(stop)} />
