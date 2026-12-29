// What the connected controllers say, read frame by frame and turned into events: no React and
// no page here, so that it can be tested as it is. The desktop view (useGamepadNavigation) and
// Big Picture (components/bigpicture/useBigInput) act on the same events.
import { isMac } from "./platform.ts";

export type Direction = "up" | "down" | "left" | "right";

/** A button by its place on the pad, under the name it has on an Xbox controller. */
export type PadButton = "a" | "b" | "x" | "y" | "lb" | "rb" | "lt" | "rt" | "view" | "menu";

export type PadEvent =
  | { type: "direction"; direction: Direction; repeat: boolean; pad: number }
  | { type: "press"; button: PadButton; pad: number }
  /** The button is still down after HOLD_MS; its press was already told. Told once. */
  | { type: "hold"; button: PadButton; pad: number };

/** The part of the browser's Gamepad that is read. */
export interface PadState {
  id: string;
  index: number;
  axes: readonly number[];
  buttons: readonly { pressed: boolean; value: number }[];
}

export const STICK_DEADZONE = 0.54;
export const INITIAL_REPEAT_MS = 250;
export const HOLD_REPEAT_MS = 115;
export const HOLD_MS = 600;
/**
 * The same press from two pads this close together is one press: with Steam open, Steam Input
 * shows a second, virtual controller that repeats what the real one does.
 */
export const SAME_PRESS_MS = 80;

// The browser's "standard" layout, by index
const BUTTON_ORDER: readonly PadButton[] = ["a", "b", "x", "y", "lb", "rb", "lt", "rt", "view", "menu"];
const DPAD_UP = 12;
const DPAD_DOWN = 13;
const DPAD_LEFT = 14;
const DPAD_RIGHT = 15;

function pressedButtons(pad: PadState): boolean[] {
  return pad.buttons.map((button) => button.pressed || button.value > 0.6);
}

function directionOf(pad: PadState, pressed: boolean[]): Direction | null {
  if (pressed[DPAD_UP]) return "up";
  if (pressed[DPAD_DOWN]) return "down";
  if (pressed[DPAD_LEFT]) return "left";
  if (pressed[DPAD_RIGHT]) return "right";
  const x = pad.axes[0] ?? 0;
  const y = pad.axes[1] ?? 0;
  if (Math.max(Math.abs(x), Math.abs(y)) <= STICK_DEADZONE) return null;
  // Pushed diagonally: where it is pushed the most
  if (Math.abs(x) > Math.abs(y)) return x < 0 ? "left" : "right";
  return y < 0 ? "up" : "down";
}

/** Turns what the pads say at each frame into presses and steps, with repetition. */
export class PadReader {
  private readonly before = new Map<number, boolean[]>();
  private readonly heldSince = new Map<string, number>();
  private readonly lastPress = new Map<PadButton, { at: number; pad: number }>();
  private direction: Direction | null = null;
  private repeatAt = 0;
  private onlyRecord = false;

  /**
   * The next read only takes note of what is held: a button or a direction already down when
   * Kanso comes back to the front does nothing until it is let go.
   */
  skipNext(): void {
    this.onlyRecord = true;
  }

  /** `focused`: whether the commands are for Kanso. Another window's are taken note of only. */
  read(pads: readonly (PadState | null)[], now: number, focused: boolean): PadEvent[] {
    const listening = focused && !this.onlyRecord;
    this.onlyRecord = false;
    const events: PadEvent[] = [];
    let direction: { value: Direction; pad: number } | null = null;

    for (const pad of pads) {
      if (!pad) continue;
      const pressed = pressedButtons(pad);
      if (!direction) {
        const value = directionOf(pad, pressed);
        if (value) direction = { value, pad: pad.index };
      }
      const before = this.before.get(pad.index) ?? [];
      this.before.set(pad.index, pressed);
      BUTTON_ORDER.forEach((button, index) => {
        const key = `${pad.index}:${button}`;
        if (!pressed[index] || !listening) {
          this.heldSince.delete(key);
          return;
        }
        if (!before[index]) {
          const last = this.lastPress.get(button);
          if (last && last.pad !== pad.index && now - last.at < SAME_PRESS_MS) return;
          this.lastPress.set(button, { at: now, pad: pad.index });
          this.heldSince.set(key, now);
          events.push({ type: "press", button, pad: pad.index });
          return;
        }
        const since = this.heldSince.get(key);
        if (since !== undefined && now - since >= HOLD_MS) {
          this.heldSince.delete(key);
          events.push({ type: "hold", button, pad: pad.index });
        }
      });
    }

    if (!listening) {
      this.direction = direction?.value ?? null;
      this.repeatAt = Number.POSITIVE_INFINITY;
    } else if (!direction) {
      this.direction = null;
    } else if (direction.value !== this.direction) {
      this.direction = direction.value;
      this.repeatAt = now + INITIAL_REPEAT_MS;
      events.push({ type: "direction", direction: direction.value, repeat: false, pad: direction.pad });
    } else if (now >= this.repeatAt) {
      this.repeatAt = now + HOLD_REPEAT_MS;
      events.push({ type: "direction", direction: direction.value, repeat: true, pad: direction.pad });
    }
    return events;
  }
}

/** Whose signs the buttons of a controller carry. */
export type PadKind = "xbox" | "playstation" | "nintendo";

/** Tells it from the name the browser gives the controller; Xbox when nothing says otherwise. */
export function padKind(id: string): PadKind {
  // Through XInput every controller calls itself an Xbox one, and Steam Input's always does
  if (/xinput|xbox/i.test(id)) return "xbox";
  // On a Mac the numbers of the maker, where they are, start the name and lose their zeros
  if (/^54c-|054c|playstation|dualshock|dualsense/i.test(id)) return "playstation";
  if (/^57e-|057e|nintendo|joy-?con|switch|^pro controller/i.test(id)) return "nintendo";
  return "xbox";
}

/** What is written on each button, by kind of controller. The first four go by place. */
export const PAD_LABELS: Record<PadKind, Record<PadButton, string>> = {
  xbox: { a: "A", b: "B", x: "X", y: "Y", lb: "LB", rb: "RB", lt: "LT", rt: "RT", view: "⧉", menu: "☰" },
  playstation: { a: "✕", b: "○", x: "□", y: "△", lb: "L1", rb: "R1", lt: "L2", rt: "R2", view: "Create", menu: "Options" },
  nintendo: { a: "B", b: "A", x: "Y", y: "X", lb: "L", rb: "R", lt: "ZL", rt: "ZR", view: "−", menu: "+" },
};

/**
 * The sign of a button on the controller in hand. macOS tells the first four of a Nintendo
 * controller by the letter on them, not by their place: what comes as A is the one marked A.
 */
export function padLabel(kind: PadKind, button: PadButton, mac = isMac): string {
  return PAD_LABELS[mac && kind === "nintendo" && /^[abxy]$/.test(button) ? "xbox" : kind][button];
}

/** How long after a command the same one from another source is an echo of it. */
export const ECHO_MS = 130;

/**
 * Drops the echo of a command. With Steam open, Steam Input may turn the controller's buttons
 * into keys of the keyboard too, so that one press arrives twice.
 */
export class EchoFilter {
  private readonly last = new Map<string, { source: string; at: number }>();

  accept(source: string, command: string, now: number): boolean {
    const last = this.last.get(command);
    if (last && last.source !== source && now - last.at < ECHO_MS) return false;
    this.last.set(command, { source, at: now });
    return true;
  }
}

/** How far a stick is pushed when Steam Input may be moving the pointer with it. */
const NUDGE = 0.25;
/** An axis that changes by less than this is not being moved. */
const AXIS_NOISE = 0.05;
/**
 * What has been down for this long without a change is not somebody pressing: a trigger under
 * a cushion, or the pedal of a wheel that rests at one end. It must not keep the keyboard out.
 */
export const STUCK_MS = 5000;

/**
 * Knows whether somebody is using a controller at this moment. With Steam open, each of its
 * buttons may also be some key of the keyboard or a click, and which one is up to the layout
 * chosen in Steam: what arrives together with the controller is taken as the same press.
 */
export class PadWatch {
  /** What is down, and since when. */
  private down = new Map<string, number>();
  private readonly axes = new Map<string, { value: number; movedAt: number }>();
  private releasedAt = Number.NEGATIVE_INFINITY;

  /** Takes note of what is down now. To be called at each frame, and when a key arrives. */
  see(pads: readonly (PadState | null)[], now: number): void {
    const down = new Map<string, number>();
    const axes = new Set<string>();
    for (const pad of pads) {
      if (!pad) continue;
      pressedButtons(pad).forEach((pressed, index) => {
        const key = `${pad.index}:${index}`;
        if (pressed) down.set(key, this.down.get(key) ?? now);
      });
      pad.axes.forEach((value, index) => {
        const axis = `${pad.index}:axis${index}`;
        axes.add(axis);
        const before = this.axes.get(axis);
        // Where an axis is found the first time is where it rests
        if (!before) this.axes.set(axis, { value, movedAt: Number.NEGATIVE_INFINITY });
        else if (Math.abs(value - before.value) > AXIS_NOISE) this.axes.set(axis, { value, movedAt: now });
        if (Math.abs(value) <= STICK_DEADZONE) return;
        const key = `${axis}${value < 0 ? "-" : "+"}`;
        down.set(key, this.down.get(key) ?? (before ? now : Number.NEGATIVE_INFINITY));
      });
    }
    for (const axis of this.axes.keys()) if (!axes.has(axis)) this.axes.delete(axis);
    for (const key of this.down.keys()) if (!down.has(key)) this.releasedAt = now;
    this.down = down;
  }

  /** Something is pressed, or was let go a moment ago: a key or a click now is its echo. */
  isBusy(now: number): boolean {
    if (now - this.releasedAt < ECHO_MS) return true;
    return [...this.down.values()].some((since) => now - since < STUCK_MS);
  }

  /** A stick is being pushed, if only a little: the pointer that moves now moves with it. */
  isNudged(now: number): boolean {
    return [...this.axes.values()].some(
      ({ value, movedAt }) => now - movedAt < (Math.abs(value) > NUDGE ? STUCK_MS : ECHO_MS)
    );
  }
}
