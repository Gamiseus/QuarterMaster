<script lang="ts">
  // Plays a sound of the mod or the game, by its file or its name; again stops it.
  import { t } from "../../lib/i18n.svelte";
  import { call } from "../../lib/api";
  import { commands } from "../../lib/bindings";
  import { IconClose, IconLaunch } from "../../components/icons";
  import { IconButton } from "../../components/ui";
  import { engine } from "../../lib/stores/engine.svelte";

  let { name }: { name: string } = $props();

  let audio = $state.raw<HTMLAudioElement | null>(null);

  $effect(() => {
    void name;
    return stop;
  });

  function stop() {
    audio?.pause();
    audio = null;
  }

  async function play() {
    if (audio) return stop();
    const folder = engine.folder;
    if (!folder) return;
    const url = await call(commands.engineSound(folder, name));
    audio = new Audio(url);
    audio.onended = () => (audio = null);
    await audio.play();
  }
</script>

<IconButton class="undo" icon={audio ? IconClose : IconLaunch} disabled={!name} label={audio ? t("modengine.sound.stop") : t("modengine.sound.play")} onclick={() => void play().catch(stop)} />
