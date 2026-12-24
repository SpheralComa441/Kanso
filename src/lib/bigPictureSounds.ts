/**
 * The short sounds of Big Picture, made on the spot with Web Audio: no file to carry, nothing
 * to license. Quiet on purpose: they accompany, and a held direction repeats them quickly.
 */
export type BigSound = "move" | "confirm" | "back" | "page" | "open" | "error";

interface Note {
  /** Hertz, at the beginning and at the end of the note. */
  from: number;
  to: number;
  /** Seconds after the sound begins, and how long it lasts. */
  at: number;
  lasts: number;
  volume: number;
  shape: OscillatorType;
}

export const SOUND_NOTES: Record<BigSound, readonly Note[]> = {
  move: [{ from: 620, to: 540, at: 0, lasts: 0.045, volume: 0.035, shape: "sine" }],
  confirm: [
    { from: 523, to: 523, at: 0, lasts: 0.08, volume: 0.05, shape: "triangle" },
    { from: 784, to: 784, at: 0.055, lasts: 0.14, volume: 0.05, shape: "triangle" },
  ],
  back: [{ from: 494, to: 330, at: 0, lasts: 0.11, volume: 0.045, shape: "triangle" }],
  page: [{ from: 370, to: 554, at: 0, lasts: 0.1, volume: 0.045, shape: "sine" }],
  open: [
    { from: 392, to: 392, at: 0, lasts: 0.08, volume: 0.04, shape: "sine" },
    { from: 587, to: 587, at: 0.05, lasts: 0.13, volume: 0.04, shape: "sine" },
  ],
  error: [
    { from: 220, to: 208, at: 0, lasts: 0.12, volume: 0.06, shape: "triangle" },
    { from: 208, to: 185, at: 0.14, lasts: 0.18, volume: 0.06, shape: "triangle" },
  ],
};

/** The audio device is let go once nothing has sounded for this long. */
const IDLE_MS = 8_000;
/** A sound that could not start within this long is late: better silent than out of step. */
const LATE_MS = 180;

export class BigSounds {
  private context: AudioContext | null = null;
  private idle: ReturnType<typeof setTimeout> | undefined;
  private wanted: { sound: BigSound; since: number } | null = null;

  play(sound: BigSound): void {
    try {
      this.context ??= new AudioContext({ latencyHint: "interactive" });
    } catch {
      // No audio device: there is nothing to hear
      return;
    }
    const context = this.context;
    clearTimeout(this.idle);
    this.idle = setTimeout(() => void context.suspend().catch(() => {}), IDLE_MS);
    if (context.state === "running") {
      this.sound(context, sound);
      return;
    }
    const waking = this.wanted !== null;
    this.wanted = { sound, since: performance.now() };
    if (waking) return;
    context
      .resume()
      .then(() => {
        // Only the last one asked for, and only if it is still about what is on screen
        if (this.wanted && performance.now() - this.wanted.since < LATE_MS) this.sound(context, this.wanted.sound);
      })
      .catch(() => {})
      .finally(() => {
        this.wanted = null;
      });
  }

  close(): void {
    clearTimeout(this.idle);
    void this.context?.close().catch(() => {});
    this.context = null;
  }

  private sound(context: AudioContext, sound: BigSound): void {
    for (const note of SOUND_NOTES[sound]) {
      const start = context.currentTime + note.at;
      const end = start + note.lasts;
      const tone = context.createOscillator();
      const volume = context.createGain();
      tone.type = note.shape;
      tone.frequency.setValueAtTime(note.from, start);
      tone.frequency.linearRampToValueAtTime(note.to, end);
      // In and out in a moment: a note cut short clicks
      volume.gain.setValueAtTime(0, start);
      volume.gain.linearRampToValueAtTime(note.volume, start + 0.006);
      volume.gain.exponentialRampToValueAtTime(0.0001, end);
      tone.connect(volume).connect(context.destination);
      tone.start(start);
      tone.stop(end + 0.01);
    }
  }
}
