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
import { commandKey, commandOfKey, commandOfPad, isKeyOfOthers, type BigCommand } from "../../lib/bigPicture";
import { ECHO_MS, EchoFilter, PadReader, padKind, PadWatch, type PadEvent, type PadKind } from "../../lib/gamepad";
import type { BigSound } from "../../lib/bigPictureSounds";
import { isMac } from "../../lib/platform";
import { findSpatialNext, focusableIn, focusedElement, isVisible } from "../../lib/spatialFocus";

/**
 * What lies over what in Big Picture: a command goes to the highest layer there is, and to
 * that one alone.
 */
export const LAYER = { page: 0, search: 1, proposals: 1, sheet: 2, dialog: 3, confirm: 4, screensaver: 5 } as const;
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
    if (!inside) return focusFirst(scope);
    // The lists go on behind the bars: from a bar one goes to what is in the bars, and to the
    // list only down, where nothing else is there
    const isListed = (control: HTMLElement) => control.closest(".big-scroll") !== null;
    const next = findSpatialNext(scope, inside, command.direction, isListed(inside) ? undefined : (one) => !isListed(one));
    if (next || command.direction !== "down") return focusBig(next);
    return focusBig(findSpatialNext(scope, inside, "down"));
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

/**
 * A key may come from Steam Input a moment before the controller tells the same press: it waits
 * this long, unless somebody has been typing until now. Also with no controller to be seen: the
 * browser shows one only from its first press on.
 */
const KEY_WAIT_MS = 40;
const TYPING_MS = 5000;
/** Volume and the like: Windows acts on them, and only if nobody here takes them. */
const SYSTEM_KEYS = /^(Audio|Media|Microphone|Brightness|Launch|Browser)/;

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
  filters: "move",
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
    const watch = new PadWatch();
    const isPadBusy = () => {
      const now = performance.now();
      watch.see(connectedPads(), now);
      return watch.isBusy(now);
    };
    /** When the keyboard was last used by somebody, and not by Steam in place of a controller. */
    let typedAt = Number.NEGATIVE_INFINITY;
    let padWasLast = false;
    let wokenAt = Number.NEGATIVE_INFINITY;
    /** Whether somebody being there only woke the screen up: then nothing else happens. */
    const onlyWakes = () => {
      if (activity.current?.() !== false) return performance.now() - wokenAt < ECHO_MS;
      wokenAt = performance.now();
      return true;
    };
    // The button that opened Big Picture may still be down. A controller not seen yet shows
    // itself with its first press instead, and that one counts
    if (connectedPads().some(Boolean)) reader.skipNext();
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
      typedAt = Number.NEGATIVE_INFINITY;
      padWasLast = true;
      // On a sleeping screen the first button only wakes it up
      if (onlyWakes() || !command) return;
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
      watch.see(pads, now);
      for (const event of reader.read(pads, now, true)) onPadEvent(event, pads);
      frame = requestAnimationFrame(look);
    };
    const listen = () => {
      window.clearTimeout(timer);
      if (!frame) frame = requestAnimationFrame(look);
    };

    let waiting: KeyboardEvent[] = [];
    let keyTimer = 0;
    const onKeyDown = (event: KeyboardEvent) => {
      if (isKeyOfOthers(event, isMac)) return;
      if (SYSTEM_KEYS.test(event.key)) {
        activity.current?.();
        return;
      }
      if (isPadBusy()) {
        event.preventDefault();
        return;
      }
      if (waiting.length === 0 && performance.now() - typedAt < TYPING_MS) {
        onKey(event);
        return;
      }
      event.preventDefault();
      waiting.push(event);
      if (waiting.length > 1) return;
      keyTimer = window.setTimeout(() => {
        const keys = waiting;
        waiting = [];
        if (!isPadBusy()) keys.forEach(onKey);
      }, KEY_WAIT_MS);
    };
    /** A key pressed by somebody on a keyboard. */
    const onKey = (event: KeyboardEvent) => {
      typedAt = performance.now();
      padWasLast = false;
      const top = handlers.current.reduce((highest, entry) => Math.max(highest, entry.layer), 0);
      if (onlyWakes()) {
        event.preventDefault();
        return;
      }
      if (event.key === "Tab") {
        event.preventDefault();
        focusByTab(event.shiftKey ? -1 : 1);
        return;
      }
      // Kept down, Enter would press by itself whatever gets the focus next: a cover, then Play
      if ((event.key === "Enter" || event.key === " ") && event.repeat) {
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
    let lastX: number | null = null;
    let lastY: number | null = null;
    const onPointer = (event: MouseEvent) => {
      // Content moving under a still mouse is told as a movement too
      const isStill = lastX === null || (event.screenX === lastX && event.screenY === lastY);
      lastX = event.screenX;
      lastY = event.screenY;
      if (event.type === "mousemove" && (isStill || watch.isNudged(performance.now()))) return;
      delete root.dataset.bigPointer;
      window.clearTimeout(pointerTimer);
      pointerTimer = window.setTimeout(hidePointer, POINTER_MS);
      if (activity.current?.() === false) wokenAt = performance.now();
    };
    // A click that is the controller's own press does nothing. Nor does the first one after
    // the controller where no pointer is to be seen: whoever takes the mouse moves it first
    let isEcho = false;
    // A finger on the screen moves no pointer before, and Steam has no finger
    let isTouch = false;
    const onPointerDown = (event: PointerEvent) => {
      isTouch = event.pointerType === "touch";
    };
    const onClick = (event: MouseEvent) => {
      // The ones made here, for the controller, are not told by the browser
      if (!event.isTrusted || isTouch) return;
      if (event.type === "mousedown") isEcho = padWasLast && root.dataset.bigPointer === "hidden";
      if (!isEcho && !isPadBusy()) {
        if (event.type === "mousedown") padWasLast = false;
        return;
      }
      if (event.type === "mousedown") isEcho = true;
      event.preventDefault();
      event.stopImmediatePropagation();
    };
    // The webview of a Mac moves the focus to a button that is clicked only when the page gave it
    // a tabindex: without one the focus is lost, and Home does not know what was chosen
    const letFocusFollow = (event: MouseEvent) => {
      const button = event.target instanceof Element ? event.target.closest("button") : null;
      if (button && !button.hasAttribute("tabindex")) button.tabIndex = 0;
    };
    const onWheel = (event: WheelEvent) => {
      if (isPadBusy() || watch.isNudged(performance.now())) event.preventDefault();
    };
    const clicks = ["mousedown", "mouseup", "click", "dblclick", "auxclick", "contextmenu"] as const;

    listen();
    window.addEventListener("gamepadconnected", listen);
    window.addEventListener("focus", listen);
    document.addEventListener("visibilitychange", listen);
    window.addEventListener("keydown", onKeyDown);
    // Before anything on the page hears of it
    window.addEventListener("pointerdown", onPointerDown, { capture: true });
    clicks.forEach((type) => window.addEventListener(type, onClick, { capture: true }));
    if (isMac) window.addEventListener("mousedown", letFocusFollow, { capture: true });
    window.addEventListener("wheel", onWheel, { passive: false });
    window.addEventListener("mousemove", onPointer, { passive: true });
    window.addEventListener("mousedown", onPointer, { passive: true });
    return () => {
      cancelAnimationFrame(frame);
      window.clearTimeout(timer);
      window.clearTimeout(keyTimer);
      window.clearTimeout(pointerTimer);
      delete root.dataset.bigPointer;
      window.removeEventListener("gamepadconnected", listen);
      window.removeEventListener("focus", listen);
      document.removeEventListener("visibilitychange", listen);
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("pointerdown", onPointerDown, { capture: true });
      clicks.forEach((type) => window.removeEventListener(type, onClick, { capture: true }));
      window.removeEventListener("mousedown", letFocusFollow, { capture: true });
      window.removeEventListener("wheel", onWheel);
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
