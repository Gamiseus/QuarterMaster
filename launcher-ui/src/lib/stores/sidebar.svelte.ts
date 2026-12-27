const KEY = "qm.sidebar.folded";

/** Whether the left pane is folded to a strip of icons; remembered on this computer. */
class SidebarStore {
  folded = $state(read());
  /** The other set of mods is folded out below the profiles. */
  otherOpen = $state(false);
  /** A profile picked elsewhere (the search box): the list of profiles asks to switch to it, then clears this. */
  pickedProfile = $state<string | null>(null);

  toggle(): void {
    this.folded = !this.folded;
    try {
      localStorage.setItem(KEY, String(this.folded));
    } catch {
      // Storage can be blocked; the choice then lasts for this session only.
    }
  }
}

function read(): boolean {
  try {
    return localStorage.getItem(KEY) === "true";
  } catch {
    return false;
  }
}

export const sidebar = new SidebarStore();
