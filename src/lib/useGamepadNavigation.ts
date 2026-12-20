import { useEffect, useRef } from "react";

interface GamepadNavigationOptions {
  enabled: boolean;
  onCyclePage?: (delta: -1 | 1) => void;
  onTogglePalette?: () => void;
}

type Direction = "up" | "down" | "left" | "right";

const STICK_DEADZONE = 0.54;
const INITIAL_REPEAT_MS = 250;
const HOLD_REPEAT_MS = 115;

const FOCUSABLE_SELECTOR = [
  "button:not([disabled]):not([tabindex='-1'])",
  "[href]:not([tabindex='-1'])",
  "input:not([disabled]):not([type='hidden']):not([tabindex='-1'])",
  "select:not([disabled]):not([tabindex='-1'])",
  "textarea:not([disabled]):not([tabindex='-1'])",
  "[tabindex]:not([disabled]):not([tabindex='-1'])",
].join(",");

function isVisible(el: HTMLElement): boolean {
  if (!el.isConnected) return false;
  if (el.closest("[inert]")) return false;
  const style = window.getComputedStyle(el);
  if (style.display === "none" || style.visibility === "hidden") return false;
  const rect = el.getBoundingClientRect();
  return rect.width > 2 && rect.height > 2;
}

function activeScopeRoot(): ParentNode {
  const dialogs = Array.from(
    document.querySelectorAll<HTMLElement>('[role="dialog"]')
  ).filter(isVisible);
  return dialogs.length > 0 ? dialogs[dialogs.length - 1] : document;
}

function findSpatialNext(current: HTMLElement | null, dir: Direction): HTMLElement | null {
  const scope = activeScopeRoot();
  const candidates = Array.from(
    scope.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)
  ).filter(isVisible);
  if (candidates.length === 0) return null;
  if (!current || !candidates.includes(current)) {
    return candidates[0];
  }

  const from = current.getBoundingClientRect();
  const fx = from.left + from.width / 2;
  const fy = from.top + from.height / 2;

  let best: HTMLElement | null = null;
  let bestScore = Number.POSITIVE_INFINITY;

  for (const el of candidates) {
    if (el === current) continue;
    const rect = el.getBoundingClientRect();
    const cx = rect.left + rect.width / 2;
    const cy = rect.top + rect.height / 2;
    const dx = cx - fx;
    const dy = cy - fy;

    const primary =
      dir === "right" ? dx : dir === "left" ? -dx : dir === "down" ? dy : -dy;
    if (primary <= 4) continue;

    const orthogonal = dir === "left" || dir === "right" ? Math.abs(dy) : Math.abs(dx);
    // Favor elements aligned along the chosen axis while still allowing row/column jumps
    const score = primary + orthogonal * 2.6;
    if (score < bestScore) {
      bestScore = score;
      best = el;
    }
  }

  return best;
}

/**
 * Optional W3C Gamepad API navigation for couch / controller setups.
 * Sleeps with zero polling overhead while no controller is connected or the window is hidden;
 * ignores the pad while another window has the focus.
 */
export function useGamepadNavigation({
  enabled,
  onCyclePage,
  onTogglePalette,
}: GamepadNavigationOptions): void {
  const callbacksRef = useRef({ onCyclePage, onTogglePalette });
  callbacksRef.current = { onCyclePage, onTogglePalette };

  useEffect(() => {
    if (!enabled || typeof navigator === "undefined" || typeof navigator.getGamepads !== "function") {
      document.documentElement.removeAttribute("data-gamepad-active");
      return;
    }

    let rafId: number | null = null;
    let lastDir: Direction | null = null;
    let nextRepeatAt = 0;
    // Set when the window is shown again: that first frame only records what is held
    let resumed = false;
    const prevButtons = new Map<number, boolean[]>();

    const markGamepadActive = () => {
      document.documentElement.setAttribute("data-gamepad-active", "");
    };
    const clearGamepadActive = () => {
      document.documentElement.removeAttribute("data-gamepad-active");
    };

    const hasAnyPad = (): boolean => {
      try {
        return Array.from(navigator.getGamepads()).some(Boolean);
      } catch {
        return false;
      }
    };

    const stepDirection = (dir: Direction) => {
      markGamepadActive();
      const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      // Inside the Command Palette input, ArrowUp/ArrowDown drive its own list selection
      if (active?.id === "command-palette-input" && (dir === "up" || dir === "down")) {
        active.dispatchEvent(
          new KeyboardEvent("keydown", {
            key: dir === "down" ? "ArrowDown" : "ArrowUp",
            bubbles: true,
            cancelable: true,
          })
        );
        return;
      }
      const next = findSpatialNext(active, dir);
      if (next) {
        next.focus({ preventScroll: false });
        next.scrollIntoView({ block: "nearest", inline: "nearest" });
      }
    };

    const poll = (now: number) => {
      if (document.visibilityState !== "visible" || !hasAnyPad()) {
        rafId = null;
        return;
      }

      const pads = navigator.getGamepads();
      // The pad is still read here while a game in another window is played with it
      const focused = document.hasFocus() && !resumed;
      resumed = false;
      let activeDir: Direction | null = null;

      for (const pad of pads) {
        if (!pad) continue;
        const pressed = pad.buttons.map((b) => b.pressed || b.value > 0.6);

        if (!activeDir) {
          const ax = pad.axes[0] ?? 0;
          const ay = pad.axes[1] ?? 0;
          if (pressed[12] || ay < -STICK_DEADZONE) activeDir = "up";
          else if (pressed[13] || ay > STICK_DEADZONE) activeDir = "down";
          else if (pressed[14] || ax < -STICK_DEADZONE) activeDir = "left";
          else if (pressed[15] || ax > STICK_DEADZONE) activeDir = "right";
        }

        if (!focused) {
          // Still remembered: a button held while coming back here is not a new press
          prevButtons.set(pad.index, pressed);
          continue;
        }
        const prev = prevButtons.get(pad.index) ?? [];
        const justPressed = (idx: number) => Boolean(pressed[idx] && !prev[idx]);

        // A (south): activate focused control
        if (justPressed(0)) {
          markGamepadActive();
          const active =
            document.activeElement instanceof HTMLElement ? document.activeElement : null;
          if (active?.id === "command-palette-input") {
            active.dispatchEvent(
              new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true })
            );
          } else if (
            active &&
            active !== document.body &&
            active !== document.documentElement &&
            isVisible(active)
          ) {
            active.click();
          } else {
            const first = findSpatialNext(null, "down");
            first?.focus();
          }
        }

        // B (east): Escape / back
        if (justPressed(1)) {
          markGamepadActive();
          const target =
            document.activeElement instanceof HTMLElement ? document.activeElement : window;
          target.dispatchEvent(
            new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })
          );
        }

        // Y (north): toggle Quick Command Palette
        if (justPressed(3)) {
          markGamepadActive();
          callbacksRef.current.onTogglePalette?.();
        }

        // LB / RB: cycle main pages when no modal dialog is open
        if (justPressed(4) && activeScopeRoot() === document) {
          markGamepadActive();
          callbacksRef.current.onCyclePage?.(-1);
        } else if (justPressed(5) && activeScopeRoot() === document) {
          markGamepadActive();
          callbacksRef.current.onCyclePage?.(1);
        }

        prevButtons.set(pad.index, pressed);
      }

      if (!focused) {
        // Likewise a direction held while coming back: it moves nothing until let go or changed
        lastDir = activeDir;
        nextRepeatAt = Number.POSITIVE_INFINITY;
      } else if (activeDir) {
        if (activeDir !== lastDir) {
          lastDir = activeDir;
          nextRepeatAt = now + INITIAL_REPEAT_MS;
          stepDirection(activeDir);
        } else if (now >= nextRepeatAt) {
          nextRepeatAt = now + HOLD_REPEAT_MS;
          stepDirection(activeDir);
        }
      } else {
        lastDir = null;
      }

      rafId = window.requestAnimationFrame(poll);
    };

    const startLoopIfNeeded = () => {
      if (rafId === null && document.visibilityState === "visible" && hasAnyPad()) {
        rafId = window.requestAnimationFrame(poll);
      }
    };

    const handleVisibility = () => {
      if (document.visibilityState === "visible") {
        resumed = hasAnyPad();
        startLoopIfNeeded();
      } else if (rafId !== null) {
        window.cancelAnimationFrame(rafId);
        rafId = null;
      }
    };

    window.addEventListener("gamepadconnected", startLoopIfNeeded);
    window.addEventListener("mousemove", clearGamepadActive, { passive: true });
    document.addEventListener("visibilitychange", handleVisibility);
    startLoopIfNeeded();

    return () => {
      if (rafId !== null) window.cancelAnimationFrame(rafId);
      window.removeEventListener("gamepadconnected", startLoopIfNeeded);
      window.removeEventListener("mousemove", clearGamepadActive);
      document.removeEventListener("visibilitychange", handleVisibility);
      clearGamepadActive();
    };
  }, [enabled]);
}
