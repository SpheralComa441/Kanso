import { useEffect, useLayoutEffect, useRef, type CSSProperties, type RefObject } from "react";
import { stepInGrid, type BigCommand } from "../../lib/bigPicture";
import { useWindowedItems } from "../../lib/useWindowedItems";
import { useBigPicture } from "./bigContext";
import { focusBig } from "./bigInput";
import { clearOf } from "./BigParts";

interface BigGridOptions {
  /** What the grid lists, in order. */
  ids: readonly string[];
  selectedId: string | null;
  onSelect: (id: string) => void;
  /** Which list this is: when it changes the selected item is brought into view again. */
  listKey: string;
  /**
   * The row of controls over the grid, which may not always be there: going down from it leads to
   * the selected item, going up from the grid to its control marked with `data-big-up`, or to the
   * first.
   */
  above: string;
  /** What is under the last row, if anything. */
  below?: string;
}

interface BigGrid {
  containerRef: RefObject<HTMLDivElement>;
  start: number;
  end: number;
  style: CSSProperties;
  selectedAt: number;
  /** The item that has the focus, `null` when the focus is elsewhere. */
  focusedAt: () => number | null;
  /** Selects an item, with its row in the middle of the page. */
  goTo: (index: number, smooth: boolean) => void;
  /**
   * Moves in the grid, into it and out of it, Back from the controls included; `false` when the
   * command is not about the grid.
   */
  move: (command: BigCommand) => boolean;
  /** From the grid to the controls over it, leaving the list where it is, and back. */
  toggleAbove: () => void;
  /** How many items the rows that are whole on the page hold. */
  screenful: () => number;
}

/** How far apart two rows are. The cell that has the focus is drawn larger: its own height counts. */
const pitchOf = (grid: HTMLElement, cell: Element) =>
  (parseFloat(getComputedStyle(cell).height) || cell.getBoundingClientRect().height) +
  (parseFloat(getComputedStyle(grid).rowGap) || 0);

const columnsOf = (grid: HTMLElement) => getComputedStyle(grid).gridTemplateColumns.split(" ").filter(Boolean).length;

/**
 * A long grid driven with the controller. Only the rows in view exist, so where a step lands is
 * worked out from the list and not from what is drawn: the focus follows once the item is there.
 */
export function useBigGrid({ ids, selectedId, onSelect, listKey, above, below }: BigGridOptions): BigGrid {
  const { still } = useBigPicture();
  const { containerRef, start, end, style } = useWindowedItems<HTMLDivElement>(ids.length, "big");
  /** Where the selection was last: what is selected may leave the list, and its place stays. */
  const lastAt = useRef(0);
  const found = selectedId === null ? 0 : ids.indexOf(selectedId);
  const selectedAt = found >= 0 ? found : Math.min(lastAt.current, Math.max(0, ids.length - 1));
  useEffect(() => {
    lastAt.current = selectedAt;
  });
  /** The item whose row could not be scrolled to yet. */
  const unshown = useRef<number | null>(null);
  /** The item to give the focus to as soon as it is drawn. */
  const wanted = useRef<number | null>(null);

  const focusWanted = () => {
    if (wanted.current === null) return;
    const cell = containerRef.current?.querySelector<HTMLElement>(`[data-index="${wanted.current}"]`);
    if (!cell) return;
    wanted.current = null;
    cell.focus({ preventScroll: true });
  };
  /** Scrolls to the row of an item, in the middle of what is free on the page. */
  const show = (index: number, smooth: boolean) => {
    const grid = containerRef.current;
    const scroller = grid?.closest<HTMLElement>(".scroll-area");
    const cell = grid?.firstElementChild;
    if (!grid || !scroller) return;
    if (!cell) {
      // Nothing is drawn yet of a list that was empty until now
      unshown.current = ids.length > 0 ? index : null;
      return;
    }
    const pitch = pitchOf(grid, cell);
    const gridTop = grid.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop;
    const { over, under } = clearOf(scroller);
    const free = scroller.clientHeight - over - under;
    const columns = columnsOf(grid);
    const top = gridTop + Math.floor(index / columns) * pitch - over - (free - pitch) / 2;
    scroller.scrollTo({ top, behavior: smooth && !still ? "smooth" : "instant" });
    // A list just grown is as tall as all its rows only once they are measured, and until then
    // it does not scroll that far
    const gap = parseFloat(getComputedStyle(grid).rowGap) || 0;
    unshown.current = grid.offsetHeight + 1 < Math.ceil(ids.length / columns) * pitch - gap ? index : null;
  };
  useLayoutEffect(() => {
    if (unshown.current !== null) show(unshown.current, false);
    focusWanted();
  });
  const goTo = (index: number, smooth: boolean) => {
    if (ids[index] === undefined) return;
    wanted.current = index;
    onSelect(ids[index]);
    show(index, smooth);
    focusWanted();
  };

  const focusedAt = () => {
    const cell = (document.activeElement as HTMLElement | null)?.closest<HTMLElement>("[data-index]");
    return cell && containerRef.current?.contains(cell) ? Number(cell.dataset.index) : null;
  };

  /** The control over the grid that had the focus last. */
  const lastAbove = useRef<HTMLElement | null>(null);
  const isAbove = () => document.activeElement?.closest(above) != null;
  const focusAbove = () => {
    const last = lastAbove.current?.isConnected && lastAbove.current.closest(above) ? lastAbove.current : null;
    // The one in use, where there is one: the tab of a store
    const marked = document.querySelector<HTMLElement>(`${above} [data-big-up]`);
    return focusBig(marked ?? last ?? document.querySelector<HTMLElement>(`${above} button`));
  };
  const backToGrid = () => {
    if (!isAbove() || ids.length === 0) return false;
    lastAbove.current = document.activeElement as HTMLElement;
    goTo(selectedAt, true);
    return true;
  };
  const toggleAbove = () => {
    if (!backToGrid()) focusAbove();
  };

  const screenful = () => {
    const grid = containerRef.current;
    const scroller = grid?.closest<HTMLElement>(".scroll-area");
    const cell = grid?.firstElementChild;
    if (!grid || !scroller || !cell) return 1;
    const { over, under } = clearOf(scroller);
    return columnsOf(grid) * Math.max(1, Math.floor((scroller.clientHeight - over - under) / pitchOf(grid, cell)));
  };

  const move = (command: BigCommand) => {
    const grid = containerRef.current;
    if (command.type === "back") return backToGrid();
    if (command.type !== "move" || !grid) return false;
    const at = focusedAt();
    if (at === null) {
      // From the controls down to the item that was selected, not to the one below the button
      return command.direction === "down" && backToGrid();
    }
    const next = stepInGrid(at, ids.length, columnsOf(grid), command.direction);
    if (next !== null) goTo(next, true);
    else if (command.direction === "up") return focusAbove();
    else if (command.direction === "down" && below) focusBig(document.querySelector<HTMLElement>(below));
    return true;
  };

  // Back on the page, or with another list in it: the selected item is brought into view. Back
  // on the page it also takes the focus, which nobody has, once its row is drawn
  const isNew = useRef(true);
  useLayoutEffect(() => {
    if (isNew.current && ids.length > 0 && document.activeElement === document.body) wanted.current = selectedAt;
    isNew.current = false;
    const scroller = containerRef.current?.closest<HTMLElement>(".scroll-area");
    if (!scroller) return;
    if (selectedAt === 0) scroller.scrollTop = 0;
    else show(selectedAt, false);
    // Only when the list becomes another one: not at every step in it
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [listKey]);

  // What had the focus left the list (hidden, taken off the liked ones): its place takes it
  useEffect(() => {
    if (ids.length === 0 || document.activeElement !== document.body || document.querySelector("[role=dialog]")) return;
    goTo(selectedAt, false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ids, listKey]);

  return { containerRef, start, end, style, selectedAt, focusedAt, goTo, move, toggleAbove, screenful };
}
