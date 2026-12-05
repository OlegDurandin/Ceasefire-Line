// R-UI-05: a phase is a range in the canonical command log, with its starting facings.
import type { Facing } from "./facing";

interface PhaseStart {
  side: number;
  start: number;
  facing: [number, Facing][];
}

export interface ReplaySpan extends PhaseStart {
  viewer: number;
  end: number;
}

export interface ReplaySave {
  draft: PhaseStart | null;
  last: ReplaySpan | null;
}

export class PhaseReplays {
  private draft: PhaseStart | null;
  private last: ReplaySpan | null;

  constructor(saved?: ReplaySave | null, private skipUntilHandoff = false) {
    this.draft = saved?.draft ?? null;
    this.last = saved?.last ?? null;
  }

  record(index: number, side: number, facing: ReadonlyMap<number, Facing>, nextSide?: number) {
    if (this.skipUntilHandoff) {
      this.skipUntilHandoff = nextSide === undefined;
      return;
    }
    if (!this.draft || this.draft.side !== side) this.draft = { side, start: index, facing: [...facing] };
    if (nextSide === undefined) return;
    this.last = nextSide === side ? null : { ...this.draft, viewer: nextSide, end: index + 1 };
    this.draft = null;
  }

  undo(length: number) {
    if (this.draft && length <= this.draft.start) this.draft = null;
  }

  forSide(side: number) {
    return this.last?.viewer === side ? this.last : null;
  }

  snapshot(): ReplaySave {
    return { draft: this.draft, last: this.last };
  }
}

const CHECKPOINT_INTERVAL = 8;
const CHECKPOINT_LIMIT = 12;

/** Forward applies only new commands. Rewind uses a recent checkpoint or the phase start. */
export class ReplayCursor<State, Command, Result> {
  state: State;
  position = 0;
  private checkpoints = new Map<number, State>();

  constructor(
    readonly commands: readonly Command[],
    private readonly fork: () => State,
    private readonly apply: (state: State, command: Command) => Result,
    private readonly dispose: (state: State) => void,
    private readonly checkpoint?: (state: State) => State,
  ) {
    this.state = fork();
  }

  seek(position: number): Result | undefined {
    const target = Math.max(0, Math.min(this.commands.length, position));
    if (target < this.position) {
      const index = Math.max(0, ...[...this.checkpoints.keys()].filter((position) => position <= target));
      const saved = this.checkpoints.get(index);
      const start = saved && this.checkpoint ? this.checkpoint(saved) : this.fork();
      this.dispose(this.state);
      this.state = start;
      this.position = index;
    }
    let result: Result | undefined;
    while (this.position < target) {
      result = this.apply(this.state, this.commands[this.position]!);
      this.position++;
      if (this.checkpoint && this.position % CHECKPOINT_INTERVAL === 0 && !this.checkpoints.has(this.position)) {
        this.checkpoints.set(this.position, this.checkpoint(this.state));
        if (this.checkpoints.size > CHECKPOINT_LIMIT) {
          const oldest = this.checkpoints.keys().next().value!;
          this.dispose(this.checkpoints.get(oldest)!);
          this.checkpoints.delete(oldest);
        }
      }
    }
    return result;
  }

  close() {
    this.dispose(this.state);
    for (const checkpoint of this.checkpoints.values()) this.dispose(checkpoint);
    this.checkpoints.clear();
  }
}

const index = (value: unknown): value is number => typeof value === "number" && Number.isSafeInteger(value) && value >= 0;

export function decodeReplaySave(value: unknown, length: number): ReplaySave | null {
  if (!value || typeof value !== "object") return null;
  const saved = value as { draft?: unknown; last?: unknown };
  function readStart(value: unknown): PhaseStart | null {
    if (!value || typeof value !== "object") return null;
    const { side, start, facing } = value as Partial<PhaseStart>;
    if (!index(side) || !index(start) || start >= length || !Array.isArray(facing)) return null;
    const valid = facing.filter((entry) => Array.isArray(entry) && entry.length === 2 && index(entry[0]) && (entry[1] === "left" || entry[1] === "right"));
    return { side, start, facing: valid };
  }
  const raw = saved.last as Partial<ReplaySpan> | null | undefined;
  const start = readStart(raw);
  const last = start && index(raw?.end) && raw.end > start.start && raw.end <= length && index(raw.viewer) && raw.viewer !== start.side
    ? { ...start, end: raw.end, viewer: raw.viewer } : null;
  const startOfDraft = readStart(saved.draft);
  const draft = startOfDraft && (!last || startOfDraft.start >= last.end) ? startOfDraft : null;
  return last || draft ? { last, draft } : null;
}
