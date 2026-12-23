import { call } from "../api";
import { commands, type LanguageInfo } from "../bindings";
import { i18n, t } from "../i18n.svelte";
import { formatBytes } from "../saves/format";
import { app } from "./app.svelte";
import { toasts } from "./toasts.svelte";

/** The languages to pick from besides English: on this computer, or to download. */
class LanguagesStore {
  list = $state<LanguageInfo[]>([]);
  /** The language being downloaded, by its own name. */
  downloading = $state<string | null>(null);
  #offered = false;

  async load(): Promise<void> {
    this.list = await call(commands.languagesList());
  }

  /** Picks a language ("" follows Windows), and downloads its pack first when it isn't here. */
  async pick(code: string): Promise<void> {
    const list = this.list.length ? this.list : (await this.load(), this.list);
    const chosen = list.find((l) => l.code === code);
    if (chosen && !chosen.installed) {
      await this.#install(chosen);
      return this.#changed(code);
    }
    await app.updateSettings({ language: code });
    // Following Windows can need one too.
    const missing = list.find((l) => l.code === app.settings?.language_missing);
    if (missing) {
      await this.#install(missing);
      await this.#changed(code);
    }
  }

  async #install(l: LanguageInfo): Promise<void> {
    if (this.downloading) return;
    this.downloading = l.name;
    try {
      await call(commands.languageInstall(l.code));
    } finally {
      this.downloading = null;
    }
  }

  /** Once per start: Windows is in a language QuarterMaster has, and the player was never asked. */
  async offer(): Promise<void> {
    const s = app.settings;
    if (this.#offered || !s?.first_run_completed || s.language !== "" || !s.language_missing) return;
    this.#offered = true;
    await this.load();
    const l = this.list.find((x) => x.code === s.language_missing);
    if (!l) return;
    toasts.notice(t("languages.offer", { name: l.name }), [
      { label: t("languages.download", { name: l.name, size: formatBytes(l.download) }), run: () => void this.pick(l.code).catch(() => {}) },
      { label: t("languages.keep_english"), run: () => void this.pick("en").catch(() => {}) },
    ]);
  }

  /** Asks for a language pack, adds it and picks its language. */
  async add(): Promise<void> {
    const [path] = await call(
      commands.pathsPick({ folders: false, multiple: false, filter: { name: t("languages.file_filter"), extensions: ["zip"] } }),
    );
    if (!path) return;
    const { language, left_out } = await call(commands.languageAdd(path));
    await this.#changed(language.code);
    toasts.info(t("languages.added", { name: language.name, version: language.version }));
    if (left_out.length > 0) toasts.info(t("languages.left_out", { count: left_out.length, text: left_out[0] }));
  }

  /** Removes the pack for `code` from this computer; what was in it is English again. */
  async remove(code: string): Promise<void> {
    const name = this.list.find((l) => l.code === code)?.name ?? code;
    await call(commands.languageRemove(code));
    await this.#changed("en");
    toasts.info(t("languages.removed", { name }));
  }

  async #changed(code: string): Promise<void> {
    await this.load();
    // Its texts may be new ones for the same code.
    i18n.forget();
    await app.updateSettings({ language: code });
  }
}

export const languages = new LanguagesStore();
