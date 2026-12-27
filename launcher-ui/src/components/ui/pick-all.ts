/** The first click into a field takes its whole value, so typing replaces it; the next puts the cursor. */
export function pickAll(e: MouseEvent & { currentTarget: HTMLInputElement }): void {
  if (e.button !== 0 || document.activeElement === e.currentTarget) return;
  e.preventDefault();
  e.currentTarget.focus();
  e.currentTarget.select();
}
