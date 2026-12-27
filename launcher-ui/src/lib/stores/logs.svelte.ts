import { call } from "../api";
import { commands, type LogSource, type QmEvent } from "../bindings";

/** Lines kept per source. */
export const LOG_CAP = 1000;
/** Lines read from the log file when a source is first shown. */
const SEED_LINES = 500;
const SOURCES: LogSource[] = ["runtime", "runtime_errors", "launcher"];
/** The game logs, which each profile has its own of. */
const RUNTIME: LogSource[] = ["runtime", "runtime_errors"];

export interface LogEntry {
  seq: number;
  line: string;
}

const empty = (): Record<LogSource, LogEntry[]> => ({ runtime: [], runtime_errors: [], launcher: [] });

/** One ring of recent lines per log source: seeded from the file, then fed by `log_line` events. */
class LogsStore {
  // Raw: each source's lines are replaced whole, never edited, so nothing needs a deep proxy;
  // a deep one re-wrapped every kept line on each new one (about 0.5 ms a line at the cap).
  lines = $state.raw<Record<LogSource, LogEntry[]>>(empty());
  #seq = 0;
  /** Live lines that arrived while a seed was being read; appended after it. */
  #buffers = new Map<LogSource, LogEntry[]>();
  #loadSeq = new Map<LogSource, number>();
  #loaded = new Set<LogSource>();

  #entry(line: string): LogEntry {
    return { seq: this.#seq++, line };
  }

  #set(source: LogSource, entries: LogEntry[]): void {
    this.lines = { ...this.lines, [source]: entries.length > LOG_CAP ? entries.slice(entries.length - LOG_CAP) : entries };
  }

  /** Windows can report a write to the open launcher log long after it, when the seed already holds
   *  the line. Each line there starts with its own time, so an equal one is the same line. */
  #repeats(source: LogSource, line: string, kept: LogEntry[]): boolean {
    return source === "launcher" && kept.some((l) => l.line === line);
  }

  /** Seeds `source` from its file; events that arrive meanwhile are kept and appended. */
  async load(source: LogSource): Promise<void> {
    const seq = (this.#loadSeq.get(source) ?? 0) + 1;
    this.#loadSeq.set(source, seq);
    this.#buffers.set(source, []);
    this.#loaded.add(source);
    let tail: string[] | null = null;
    try {
      tail = await call(commands.logsTail(source, SEED_LINES));
    } finally {
      if (this.#loadSeq.get(source) === seq) {
        const buffered = this.#buffers.get(source) ?? [];
        this.#buffers.delete(source);
        // A failed seed keeps the current lines and the live ones that arrived meanwhile.
        const base = tail === null ? this.lines[source] : tail.map((l) => this.#entry(l));
        this.#set(source, [...base, ...buffered.filter((b) => !this.#repeats(source, b.line, base))]);
      }
    }
  }

  /** Loads `source` the first time it is shown. */
  ensureLoaded(source: LogSource): void {
    if (!this.#loaded.has(source)) this.load(source).catch(() => {});
  }

  clear(source: LogSource): void {
    this.lines = { ...this.lines, [source]: [] };
  }

  handle(e: QmEvent): void {
    if (e.type === "log_line") {
      const entry = this.#entry(e.line);
      const buffer = this.#buffers.get(e.source);
      if (buffer) buffer.push(entry);
      else if (!this.#repeats(e.source, e.line, this.lines[e.source])) this.#set(e.source, [...this.lines[e.source], entry]);
    }
  }

  /** Another profile is in use: its game logs are other files. */
  reloadGame(): void {
    for (const s of RUNTIME) if (this.#loaded.has(s)) this.load(s).catch(() => {});
  }

  /** Test-only: empty every source. */
  reset(): void {
    this.lines = empty();
    this.#buffers.clear();
    this.#loaded.clear();
    for (const s of SOURCES) this.#loadSeq.set(s, (this.#loadSeq.get(s) ?? 0) + 1);
  }
}

export const logs = new LogsStore();
