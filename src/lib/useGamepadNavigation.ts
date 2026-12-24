import { useEffect, useRef } from "react";
import { PadReader, type Direction, type PadEvent } from "./gamepad";
import { findSpatialNext, focusedElement, isVisible } from "./spatialFocus";

interface GamepadNavigationOptions {
  enabled: boolean;
  onCyclePage?: (delta: -1 | 1) => void;
  onTogglePalette?: () => void;
  /** The menu button (☰) was held: Big Picture is asked for. */
  onOpenBigPicture?: () => void;
}

function activeScopeRoot(): ParentNode {
  const dialogs = Array.from(
    document.querySelectorAll<HTMLElement>('[role="dialog"]')
  ).filter(isVisible);
  return dialogs.length > 0 ? dialogs[dialogs.length - 1] : document;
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
  onOpenBigPicture,
}: GamepadNavigationOptions): void {
  const callbacksRef = useRef({ onCyclePage, onTogglePalette, onOpenBigPicture });
  callbacksRef.current = { onCyclePage, onTogglePalette, onOpenBigPicture };

  useEffect(() => {
    if (!enabled || typeof navigator === "undefined" || typeof navigator.getGamepads !== "function") {
      document.documentElement.removeAttribute("data-gamepad-active");
      return;
    }

    let rafId: number | null = null;
    const reader = new PadReader();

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
      const next = findSpatialNext(activeScopeRoot(), active, dir);
      if (next) {
        next.focus({ preventScroll: false });
        next.scrollIntoView({ block: "nearest", inline: "nearest" });
      }
    };

    /** A (south): activate the focused control. */
    const activate = () => {
      markGamepadActive();
      const active = focusedElement();
      if (active?.id === "command-palette-input") {
        active.dispatchEvent(
          new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true })
        );
      } else if (active && isVisible(active)) {
        active.click();
      } else {
        findSpatialNext(activeScopeRoot(), null, "down")?.focus();
      }
    };

    const act = (event: PadEvent) => {
      if (event.type === "direction") {
        stepDirection(event.direction);
        return;
      }
      if (event.type === "hold") {
        if (event.button === "menu" && activeScopeRoot() === document) {
          callbacksRef.current.onOpenBigPicture?.();
        }
        return;
      }
      switch (event.button) {
        case "a":
          activate();
          break;
        // B (east): Escape / back
        case "b": {
          markGamepadActive();
          const target =
            document.activeElement instanceof HTMLElement ? document.activeElement : window;
          target.dispatchEvent(
            new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })
          );
          break;
        }
        // Y (north): toggle Quick Command Palette
        case "y":
          markGamepadActive();
          callbacksRef.current.onTogglePalette?.();
          break;
        // LB / RB: cycle main pages when no modal dialog is open
        case "lb":
        case "rb":
          if (activeScopeRoot() === document) {
            markGamepadActive();
            callbacksRef.current.onCyclePage?.(event.button === "lb" ? -1 : 1);
          }
          break;
      }
    };

    const poll = (now: number) => {
      if (document.visibilityState !== "visible" || !hasAnyPad()) {
        rafId = null;
        return;
      }
      // The pad is still read here while a game in another window is played with it
      reader.read(navigator.getGamepads(), now, document.hasFocus()).forEach(act);
      rafId = window.requestAnimationFrame(poll);
    };

    const startLoopIfNeeded = () => {
      if (rafId === null && document.visibilityState === "visible" && hasAnyPad()) {
        rafId = window.requestAnimationFrame(poll);
      }
    };

    const handleVisibility = () => {
      if (document.visibilityState === "visible") {
        if (hasAnyPad()) reader.skipNext();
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
      rafId = null;
      window.removeEventListener("gamepadconnected", startLoopIfNeeded);
      window.removeEventListener("mousemove", clearGamepadActive);
      document.removeEventListener("visibilitychange", handleVisibility);
      clearGamepadActive();
    };
  }, [enabled]);
}
