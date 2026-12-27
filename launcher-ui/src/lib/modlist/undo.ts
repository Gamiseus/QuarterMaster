interface Step<T> {
  state: T;
  /** What the change was, for the Undo and Redo buttons. */
  name: string;
}

/** Bounded undo/redo history of whole-state snapshots. */
export class UndoStack<T> {
  private past: Step<T>[] = [];
  private future: Step<T>[] = [];
  private readonly limit: number;

  constructor(limit = 50) {
    this.limit = limit;
  }

  /** Record the state as it was before a change; invalidates redo. */
  push(state: T, name = ""): void {
    this.past.push({ state, name });
    if (this.past.length > this.limit) this.past.shift();
    this.future = [];
  }

  undo(current: T): T | null {
    return move(this.past, this.future, current);
  }

  redo(current: T): T | null {
    return move(this.future, this.past, current);
  }

  /** The change Undo takes back; null when there is none. */
  get undoName(): string | null {
    return this.past.at(-1)?.name ?? null;
  }

  get redoName(): string | null {
    return this.future.at(-1)?.name ?? null;
  }

  get canUndo(): boolean {
    return this.past.length > 0;
  }

  get canRedo(): boolean {
    return this.future.length > 0;
  }

  clear(): void {
    this.past = [];
    this.future = [];
  }
}

function move<T>(from: Step<T>[], to: Step<T>[], current: T): T | null {
  const step = from.pop();
  if (!step) return null;
  to.push({ state: current, name: step.name });
  return step.state;
}
