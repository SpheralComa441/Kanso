// Moving the focus with a direction instead of Tab: which control is the next one up, down,
// left or right of the one in focus.
import type { Direction } from "./gamepad";

export interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/**
 * The index of the box to go to from `from`, or -1 when there is none that way. What lies along
 * the direction is preferred, but a row or a column can still be jumped.
 */
export function nearestBox(from: Box, boxes: readonly Box[], direction: Direction): number {
  const fromX = from.left + from.width / 2;
  const fromY = from.top + from.height / 2;
  let best = -1;
  let bestScore = Number.POSITIVE_INFINITY;
  boxes.forEach((box, index) => {
    const dx = box.left + box.width / 2 - fromX;
    const dy = box.top + box.height / 2 - fromY;
    const along = direction === "right" ? dx : direction === "left" ? -dx : direction === "down" ? dy : -dy;
    if (along <= 4) return;
    const aside = direction === "left" || direction === "right" ? Math.abs(dy) : Math.abs(dx);
    const score = along + aside * 2.6;
    if (score < bestScore) {
      bestScore = score;
      best = index;
    }
  });
  return best;
}

const FOCUSABLE_SELECTOR = [
  "button:not([disabled]):not([tabindex='-1'])",
  "[href]:not([tabindex='-1'])",
  "input:not([disabled]):not([type='hidden']):not([tabindex='-1'])",
  "select:not([disabled]):not([tabindex='-1'])",
  "textarea:not([disabled]):not([tabindex='-1'])",
  "[tabindex]:not([disabled]):not([tabindex='-1'])",
].join(",");

export function isVisible(el: HTMLElement): boolean {
  if (!el.isConnected) return false;
  if (el.closest("[inert]")) return false;
  const style = window.getComputedStyle(el);
  if (style.display === "none" || style.visibility === "hidden") return false;
  const rect = el.getBoundingClientRect();
  return rect.width > 2 && rect.height > 2;
}

/** What has the focus, when it is something other than the page itself. */
export function focusedElement(): HTMLElement | null {
  const active = document.activeElement;
  return active instanceof HTMLElement && active !== document.body && active !== document.documentElement
    ? active
    : null;
}

/** The controls in `scope` that can take the focus, in the order of the page. */
export function focusableIn(scope: ParentNode): HTMLElement[] {
  return Array.from(scope.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)).filter(isVisible);
}

/** The control to focus going `direction` from `current`; the first one when there is no current. */
export function findSpatialNext(
  scope: ParentNode,
  current: HTMLElement | null,
  direction: Direction,
  /** Which of the controls in `scope` count; without it, all of them. */
  counts: (control: HTMLElement) => boolean = () => true
): HTMLElement | null {
  const candidates = focusableIn(scope).filter(counts);
  if (candidates.length === 0) return null;
  if (!current || !candidates.includes(current)) return candidates[0];
  const others = candidates.filter((el) => el !== current);
  const index = nearestBox(
    current.getBoundingClientRect(),
    others.map((el) => el.getBoundingClientRect()),
    direction
  );
  return others[index] ?? null;
}
