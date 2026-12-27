/** What is typed for a mod's next release, kept while other tabs are looked at. */
class ReleaseDraft {
  version = $state("");
  notes = $state("");
  /** The version and the changelog are written. */
  prepared = $state(false);
  repository = $state("");
  summary = $state("");
}

const drafts = new Map<string, ReleaseDraft>();

export function releaseDraft(folder: string): ReleaseDraft {
  const have = drafts.get(folder);
  if (have) return have;
  const made = new ReleaseDraft();
  drafts.set(folder, made);
  return made;
}
