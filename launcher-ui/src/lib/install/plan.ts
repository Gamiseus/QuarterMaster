import type { ArchiveModCandidate, ImportRequest } from "../bindings";
import { t } from "../i18n.svelte";

/** What to do with a mod that is already installed (two of the backend's `ConflictPolicy` values). */
export type Choice = "upgrade" | "install_alongside";

export interface ChoiceItem {
  value: Choice;
  label: string;
  description: string;
}

/**
 * The choices for a candidate; none when the mod is not installed yet. For the installed version itself
 * there is only Reinstall: Install alongside would write the same folder.
 */
export function choicesFor(c: ArchiveModCandidate): ChoiceItem[] {
  if (c.already_installed_version === null) return [];
  if (c.already_installed_version === c.manifest.version) {
    return [{ value: "upgrade", label: t("plan.reinstall"), description: t("plan.reinstall_text") }];
  }
  return [
    {
      value: "upgrade",
      label: t("plan.upgrade"),
      description: t("plan.upgrade_text"),
    },
    {
      value: "install_alongside",
      label: t("plan.alongside"),
      description: t("plan.alongside_text"),
    },
  ];
}

/**
 * One request per distinct choice, so each policy applies only to its own mods. Mods that are not
 * installed (`null`) join the upgrade request when there is one: a policy only matters for an installed mod.
 * Requests come in order of first appearance.
 */
export function buildRequests(path: string, allowUnmanaged: boolean, selected: Map<string, Choice | null>): ImportRequest[] {
  const hasUpgrade = [...selected.values()].includes("upgrade");
  const groups = new Map<Choice | null, string[]>();
  for (const [id, choice] of selected) {
    const key = choice === null && hasUpgrade ? "upgrade" : choice;
    groups.set(key, [...(groups.get(key) ?? []), id]);
  }
  return [...groups].map(([policy, ids]) => ({
    path,
    allow_unmanaged: allowUnmanaged,
    selected_mod_ids: ids,
    conflict_policy: policy,
  }));
}
