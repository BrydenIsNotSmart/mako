export const AUTO = -1;
const tiers = [1080, 720, 480], rates = [8000, 4000, 1500]; // kbit/s, as in stream::tier
export interface Memory { at: number; quality: number }
export interface Conditions { height: number; original: number; bandwidth: number; local: boolean; slow: boolean }

/** One title. A suggestion only counts as a change once the new stream is in use. All times are milliseconds. */
export class Automatic {
  quality: number;
  private now: () => number;
  private changed = -Infinity; private down = -Infinity; private up = -Infinity;
  private calm = 180_000; private quiet = 0; private skip = 0; private waits: number[] = [];
  private failed = new Set<number>(); private full = false; private wait: number | null = null;
  constructor(now: () => number, memory?: Memory) {
    this.now = now;
    const age = memory ? now() - memory.at : Infinity;
    this.quality = memory && age >= 0 && age < 86_400_000 && tiers.includes(memory.quality) ? memory.quality : 0;
    if (memory && this.quality) this.changed = this.down = memory.at;
    this.reset();
  }
  /** Give a start, pause or seek time to settle, even when the device reports a wait afterwards. */
  reset() { this.quiet = this.now(); this.skip = this.quiet + 3000; this.wait = null; this.waits = []; }
  waiting() { const t = this.now(); if (t >= this.skip) this.wait ??= t; }
  noRoom() { this.full = true; }
  /** A failed trial can also be a stream that never starts. */
  reject(q: number) {
    if (!this.failed.has(q)) { this.failed.add(q); this.calm *= 2; }
    this.up = -Infinity; this.reset();
  }
  /** Also called during a wait so even a connection that never catches up can recover. */
  check(c: Conditions, playing: boolean): number | undefined {
    const t = this.now(), at = this.wait, elapsed = at === null ? 0 : t - at;
    if (playing || elapsed >= 2000) this.wait = null;
    if (this.full || c.slow) { this.quiet = t; this.waits = []; return; }
    // The server leaves a picture within an eighth of the requested height alone.
    const lower = tiers.filter((q) => !c.height || c.height > q + q / 8);
    if (at !== null) {
      if (elapsed < 250 || (!playing && elapsed < 2000)) return;
      this.quiet = t;
      // Some players go on after a second of video, so a slow connection can also be many short waits. At home a few mean nothing.
      this.waits = [...this.waits.filter((x) => at - x <= 60_000), at];
      if (elapsed < 2000 && this.waits.length < (c.local ? 4 : 2)) return;
      if (t - this.up < 600_000) this.reject(this.quality);
      if (t - this.changed < 20_000) return;
      const options = lower.filter((q) => !this.quality || q < this.quality);
      if (!c.bandwidth) return options[0];
      return options.find((q) => rates[tiers.indexOf(q)] <= c.bandwidth * 0.75) ?? options.at(-1);
    }
    if (!playing || !this.quality || t - this.quiet < this.calm || t - this.down < 300_000) return;
    const next = lower.filter((q) => q > this.quality).at(-1) ?? 0;
    const cost = next ? rates[tiers.indexOf(next)] : c.original;
    if (!this.failed.has(next) && cost > 0 && c.bandwidth >= cost * 1.6) return next;
  }
  /** What to remember for the next title. Going up counts too, or one bad moment would hold for a whole day. */
  applied(q: number): Memory & { lower: boolean } {
    const at = this.changed = this.now(), lower = !!q && (!this.quality || q < this.quality);
    this.quality = q; this.reset();
    if (lower) { this.down = at; this.up = -Infinity; } else this.up = at;
    return { at, quality: q, lower };
  }
}
