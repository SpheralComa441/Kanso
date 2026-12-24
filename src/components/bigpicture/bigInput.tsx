import {
  createContext,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { commandKey, commandOfKey, commandOfPad, type BigCommand } from "../../lib/bigPicture";
import { EchoFilter, PadReader, padKind, type PadEvent, type PadKind } from "../../lib/gamepad";
import type { BigSound } from "../../lib/bigPictureSounds";
import { findSpatialNext, focusableIn, focusedElement, isVisible } from "../../lib/spatialFocus";

/**
 * What lies over what in Big Picture: a command goes to the highest layer there is, and to
 * that one alone.
 */
export const LAYER = { page: 0, search: 1, sheet: 2, dialog: 3, confirm: 4, screensaver: 5 } as const;
export type Layer = (typeof LAYER)[keyof typeof LAYER];

/** `true` when the command was dealt with; otherwise moving and confirming act on the focus. */
export type CommandHandler = (command: BigCommand) => boolean;
/** The same for a key of a real keyboard, asked before it becomes a command. */
export type KeyHandler = (event: KeyboardEvent) => boolean;

/** What was used last: a controller of some kind, or the keyboard and the mouse. */
export type BigDevice = PadKind | "keyboard";

interface Registered {
  layer: Layer;
  command?: { current: CommandHandler };
  key?: { current: KeyHandler };
}

interface BigInputValue {
  device: BigDevice;
  /** Carries out a command as if a button had been pressed (the hints of the footer). */
  perform: (command: BigCommand) => void;
  register: (entry: Registered) => () => void;
}

const BigInputContext = createContext<BigInputValue | null>(null);

/** How often to look whether Kanso is in front again, while it is not. */
const AWAY_CHECK_MS = 500;
/** How long the pointer stays on screen once the mouse is still. */
const POINTER_MS = 2500;

const LAYERS_SELECTOR = "[data-big-layer]";

/** The controls the focus moves among: those of the highest layer on screen. */
function topScope(): HTMLElement | null {
  let top: HTMLElement | null = null;
  for (const scope of document.querySelectorAll<HTMLElement>(LAYERS_SELECTOR)) {
    if (!top || Number(scope.dataset.bigLayer) >= Number(top.dataset.bigLayer)) top = scope;
  }
  return top;
}

/** Puts the focus on `element` and brings it into view with some room around. */
export function focusBig(element: HTMLElement | null | undefined): boolean {
  if (!element) return false;
  element.focus({ preventScroll: true });
  // Only the list the element is in scrolls: never the page, which has nothing to scroll
  if (element.closest(".scroll-area")) element.scrollIntoView({ block: "nearest", inline: "nearest" });
  return true;
}

/** Where the focus goes in a scope when nothing in it has it. */
export function focusFirst(scope: HTMLElement | null): boolean {
  if (!scope) return false;
  const wanted = Array.from(scope.querySelectorAll<HTMLElement>("[data-big-first]")).find(isVisible);
  return focusBig(wanted ?? findSpatialNext(scope, null, "down"));
}

/** Moving and confirming where the page has nothing special to say. Whether it did anything. */
function actOnFocus(command: BigCommand): boolean {
  const scope = topScope();
  if (!scope) return false;
  const focused = focusedElement();
  const inside = focused && scope.contains(focused) && isVisible(focused) ? focused : null;
  if (command.type === "move") {
    return inside ? focusBig(findSpatialNext(scope, inside, command.direction)) : focusFirst(scope);
  }
  if (command.type !== "confirm") return false;
  if (!inside) return focusFirst(scope);
  inside.click();
  return true;
}

/** Tab goes round the controls of the highest layer: what is below stays out of reach. */
function focusByTab(delta: -1 | 1): void {
  const scope = topScope();
  if (!scope) return;
  const controls = focusableIn(scope);
  const at = controls.indexOf(document.activeElement as HTMLElement);
  if (at < 0) focusFirst(scope);
  else focusBig(controls[(at + delta + controls.length) % controls.length]);
}

function connectedPads(): (Gamepad | null)[] {
  try {
    return Array.from(navigator.getGamepads?.() ?? []);
  } catch {
    return [];
  }
}

interface BigInputProviderProps {
  children: ReactNode;
  /** The commands every page has, when the page itself does nothing with them. */
  pageCommands: CommandHandler;
  /** Something was pressed or the mouse moved; `false` when that was only to wake the screen. */
  onActivity?: () => boolean;
  /** A command did something that can be heard. */
  onSound?: (sound: BigSound) => void;
}

/** What each command sounds like. Moving is heard only when it leads somewhere. */
const SOUNDS: Record<BigCommand["type"], BigSound> = {
  move: "move",
  jump: "move",
  confirm: "confirm",
  back: "back",
  page: "page",
  search: "open",
  details: "open",
  menu: "open",
};

/**
 * Turns controllers and keyboard into the commands of Big Picture. The controller is read at
 * every frame only while Kanso is in front: behind a game it is not read at all.
 */
export function BigInputProvider({ children, pageCommands, onActivity, onSound }: BigInputProviderProps) {
  const [device, setDevice] = useState<BigDevice>("keyboard");
  const handlers = useRef<Registered[]>([]);
  const activity = useRef(onActivity);
  activity.current = onActivity;
  const heard = useRef(onSound);
  heard.current = onSound;
  const common = useRef(pageCommands);
  common.current = pageCommands;

  const value = useMemo<Omit<BigInputValue, "device">>(() => {
    const top = () => handlers.current.reduce((highest, entry) => Math.max(highest, entry.layer), 0);
    return {
      perform: (command) => {
        const layer = top();
        // The last one registered first: a part of a page speaks before the page
        for (const entry of [...handlers.current].reverse()) {
          if (entry.layer === layer && entry.command?.current(command)) return;
        }
        if (layer === LAYER.page && common.current(command)) return;
        actOnFocus(command);
      },
      register: (entry) => {
        handlers.current = [...handlers.current, entry];
        return () => {
          handlers.current = handlers.current.filter((other) => other !== entry);
        };
      },
    };
  }, []);

  useEffect(() => {
    const echoes = new EchoFilter();
    const reader = new PadReader();
    // The button that opened Big Picture may still be down
    reader.skipNext();
    let frame = 0;
    let timer = 0;
    let away = false;

    const obey = (command: BigCommand, from: BigDevice) => {
      const source = from === "keyboard" ? "keyboard" : "pad";
      if (!echoes.accept(source, commandKey(command), performance.now())) return;
      setDevice(from);
      hidePointer();
      const before = document.activeElement;
      value.perform(command);
      if (command.type !== "move" || document.activeElement !== before) heard.current?.(SOUNDS[command.type]);
    };

    const onPadEvent = (event: PadEvent, pads: (Gamepad | null)[]) => {
      const pad = pads.find((one) => one?.index === event.pad);
      const command = commandOfPad(event);
      // On a sleeping screen the first button only wakes it up
      if (activity.current?.() === false || !command) return;
      obey(command, padKind(pad?.id ?? ""));
    };

    const look = (now: number) => {
      frame = 0;
      const pads = connectedPads();
      if (!pads.some(Boolean)) return;
      if (document.visibilityState !== "visible" || !document.hasFocus()) {
        away = true;
        timer = window.setTimeout(listen, AWAY_CHECK_MS);
        return;
      }
      if (away) {
        away = false;
        reader.skipNext();
      }
      for (const event of reader.read(pads, now, true)) onPadEvent(event, pads);
      frame = requestAnimationFrame(look);
    };
    const listen = () => {
      window.clearTimeout(timer);
      if (!frame) frame = requestAnimationFrame(look);
    };

    const onKeyDown = (event: KeyboardEvent) => {
      const top = handlers.current.reduce((highest, entry) => Math.max(highest, entry.layer), 0);
      // The full-screen key belongs to who opened Big Picture
      if (event.key === "F11") return;
      if (activity.current?.() === false) {
        event.preventDefault();
        return;
      }
      if (event.key === "Tab") {
        event.preventDefault();
        focusByTab(event.shiftKey ? -1 : 1);
        return;
      }
      // Kept down, Enter would press by itself whatever gets the focus next: a cover, then Play
      if (event.key === "Enter" && event.repeat) {
        event.preventDefault();
        return;
      }
      for (const entry of [...handlers.current].reverse()) {
        if (entry.layer === top && entry.key?.current(event)) {
          event.preventDefault();
          setDevice("keyboard");
          return;
        }
      }
      const command = commandOfKey(event);
      if (!command) return;
      event.preventDefault();
      obey(command, "keyboard");
    };

    let pointerTimer = 0;
    const root = document.documentElement;
    const hidePointer = () => {
      window.clearTimeout(pointerTimer);
      root.dataset.bigPointer = "hidden";
    };
    let lastX = -1;
    let lastY = -1;
    const onPointer = (event: MouseEvent) => {
      // Content moving under a still mouse is told as a movement too
      if (event.type === "mousemove" && event.screenX === lastX && event.screenY === lastY) return;
      lastX = event.screenX;
      lastY = event.screenY;
      delete root.dataset.bigPointer;
      window.clearTimeout(pointerTimer);
      pointerTimer = window.setTimeout(hidePointer, POINTER_MS);
      activity.current?.();
    };

    listen();
    window.addEventListener("gamepadconnected", listen);
    window.addEventListener("focus", listen);
    document.addEventListener("visibilitychange", listen);
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("mousemove", onPointer, { passive: true });
    window.addEventListener("mousedown", onPointer, { passive: true });
    return () => {
      cancelAnimationFrame(frame);
      window.clearTimeout(timer);
      window.clearTimeout(pointerTimer);
      delete root.dataset.bigPointer;
      window.removeEventListener("gamepadconnected", listen);
      window.removeEventListener("focus", listen);
      document.removeEventListener("visibilitychange", listen);
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("mousemove", onPointer);
      window.removeEventListener("mousedown", onPointer);
    };
  }, [value]);

  const provided = useMemo(() => ({ ...value, device }), [value, device]);
  return <BigInputContext.Provider value={provided}>{children}</BigInputContext.Provider>;
}

export function useBigInput(): BigInputValue {
  const input = useContext(BigInputContext);
  if (!input) throw new Error("useBigInput outside Big Picture");
  return input;
}

/** Answers the commands while the component is on screen and its layer is the highest. */
export function useBigCommands(layer: Layer, handler: CommandHandler, onKey?: KeyHandler): void {
  const { register } = useBigInput();
  const command = useRef(handler);
  command.current = handler;
  const key = useRef<KeyHandler>(() => false);
  key.current = onKey ?? (() => false);
  useEffect(() => register({ layer, command, key }), [register, layer]);
}

interface BigLayerProps {
  layer: Layer;
  className?: string;
  /** Its name, for who cannot see it. A page has none: it is not a dialog. */
  label?: string;
  children: ReactNode;
}

/**
 * Something drawn over the page. It takes the focus when it opens, what is below cannot be
 * reached meanwhile, and the focus goes back where it was when it closes.
 */
export function BigLayer({ layer, className, label, children }: BigLayerProps) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const element = ref.current;
    if (!element) return;
    const before = focusedElement();
    if (!element.contains(before)) focusFirst(element);
    return () => {
      if (before?.isConnected) before.focus({ preventScroll: true });
      // What had the focus may be gone meanwhile: another control takes it, never none
      requestAnimationFrame(() => {
        if (document.activeElement === document.body) focusFirst(topScope());
      });
    };
  }, []);
  return (
    <div ref={ref} data-big-layer={layer} role="dialog" aria-modal="true" aria-label={label} className={className}>
      {children}
    </div>
  );
}
