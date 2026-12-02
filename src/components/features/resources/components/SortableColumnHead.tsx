"use client";

import { useCallback, useLayoutEffect, useRef } from "react";
import { useSortable } from "@dnd-kit/sortable";
import { ChevronDown, ChevronUp, GripVertical } from "lucide-react";
import { TableHead } from "@/components/ui/table";
import { cn } from "@/lib/utils";
import { MIN_COLUMN_WIDTH } from "@/lib/stores/table-columns-store";
import type { Column, SortDirection } from "../types";

interface SortableColumnHeadProps<T> {
  column: Column<T>;
  width?: number;
  sortKey: string | null;
  sortDirection: SortDirection;
  onSort: (key: string) => void;
  onResize?: (key: string, width: number) => void;
  resizeLabel: string;
  /** Scopes the column CSS to this table (value of data-table-scope). */
  tableScope: string;
  /** 1-based position of this column's cells within each row. */
  cellIndex: number;
}

export function SortableColumnHead<T>({
  column,
  width,
  sortKey,
  sortDirection,
  onSort,
  onResize,
  resizeLabel,
  tableScope,
  cellIndex,
}: SortableColumnHeadProps<T>) {
  const key = String(column.key);
  // Only the pointer listeners: the sortable `attributes` would turn the <th>
  // into role="button" and break the column header semantics.
  const { listeners, setNodeRef, transform, transition, isDragging } =
    useSortable({ id: key });
  const thRef = useRef<HTMLTableCellElement | null>(null);
  const setRefs = useCallback(
    (el: HTMLTableCellElement | null) => {
      thRef.current = el;
      setNodeRef(el);
    },
    [setNodeRef],
  );
  // Feed the pointer offset of the lifted column to its CSS rule.
  const dragX = isDragging ? (transform?.x ?? 0) : null;
  useLayoutEffect(() => {
    if (dragX === null) return;
    const root = thRef.current?.closest<HTMLElement>("[data-table-scope]");
    root?.style.setProperty("--column-drag-x", `${dragX}px`);
  }, [dragX]);

  // Columns that must never clip (action buttons) can't shrink below the
  // width the view designed for them, and no column below its widest badge:
  // a half-cut pill reads as a rendering bug, not as truncated text.
  const minColumnWidth = (table: HTMLTableElement | null) =>
    Math.max(
      MIN_COLUMN_WIDTH,
      column.noTruncate ? measureClassWidth(column.width) : 0,
      table ? measureBadgeWidth(table, cellIndex) : 0,
    );

  // Double-click: fit the column to its widest content, like Excel. Only the
  // rendered rows count; the virtualizer doesn't mount the rest.
  const autoFit = (e: React.MouseEvent<HTMLDivElement>) => {
    e.stopPropagation();
    const th = e.currentTarget.parentElement as HTMLElement;
    const { table, heads, previous, release } = freezeColumns(th);
    if (!table) return release();
    const before = th.offsetWidth;
    // Squeezing shrinks the scroll area; the browser would clamp scrollLeft.
    const scroller = table.parentElement;
    const scrollLeft = scroller?.scrollLeft ?? 0;
    // Squeeze the column, then read how far its content overflows.
    const others = table.offsetWidth - th.offsetWidth;
    th.style.width = `${MIN_COLUMN_WIDTH}px`;
    table.style.width = `${others + MIN_COLUMN_WIDTH}px`;
    // Same rule as the automatic widths in ResourceTable (content, with the
    // view's declared width as a floor), so a double-click on an untouched
    // column lands exactly on its default width. Only the 360px cap of the
    // automatic widths doesn't apply: a double-click shows everything.
    const fit = Math.max(
      minColumnWidth(table),
      measureClassWidth(column.width),
      measureContentWidth(th, table, cellIndex),
    );
    // Already fitted: leave the layout alone. Saving would freeze every
    // column and mark the layout as customized for a no-op.
    if (Math.abs(fit - before) <= 1) {
      heads.forEach((h, i) => (h.style.width = previous[i]));
    } else {
      th.style.width = `${fit}px`;
      onResize?.(key, fit);
    }
    release();
    if (scroller) scroller.scrollLeft = scrollLeft;
  };

  const startResize = (e: React.PointerEvent<HTMLDivElement>) => {
    // Keep the pointerdown away from the dnd-kit listeners on the <th>.
    e.stopPropagation();
    e.preventDefault();
    const handle = e.currentTarget;
    const th = handle.parentElement as HTMLElement;
    const { table, heads, previous, release } = freezeColumns(th);
    const startTableWidth = table?.offsetWidth ?? 0;
    const minWidth = minColumnWidth(table);
    const startX = e.clientX;
    const startWidth = th.offsetWidth;
    let next = startWidth;
    handle.setPointerCapture(e.pointerId);
    // Keep the resize cursor and highlight while the pointer leaves the handle.
    handle.dataset.resizing = "true";
    document.body.classList.add("cursor-col-resize");
    // Resize the DOM directly while dragging; commit once on release so the
    // persisted store isn't written on every pointermove. The table width
    // moves with the column, or fixed layout would spread the difference
    // over the other columns and the edge would drift from the pointer.
    const move = (ev: PointerEvent) => {
      next = Math.max(minWidth, startWidth + ev.clientX - startX);
      th.style.width = `${next}px`;
      if (table) table.style.width = `${startTableWidth + next - startWidth}px`;
    };
    const up = () => {
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", up);
      handle.removeEventListener("pointercancel", up);
      // A few px of jitter on a click isn't a resize; saving it would freeze
      // every width and mark the layout as customized.
      if (Math.abs(next - startWidth) >= 3) onResize?.(key, next);
      else heads.forEach((h, i) => (h.style.width = previous[i]));
      delete handle.dataset.resizing;
      document.body.classList.remove("cursor-col-resize");
      release();
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
    handle.addEventListener("pointercancel", up);
  };

  return (
    <TableHead
      ref={setRefs}
      data-column-key={key}
      {...listeners}
      style={{ width }}
      className={cn(
        "group/head relative pr-4 [&:last-child>[role=separator]]:right-0 text-xs font-medium tracking-wider bg-background cursor-grab select-none",
        column.width,
        isDragging && "cursor-grabbing",
      )}
    >
      {/* One rule moves the whole column (header and every body cell) while
          dragging. A style rule instead of per-cell props, so the memoized
          rows don't re-render on every pointer move. */}
      {(transform || isDragging) && (
        <style>
          {columnDragCss(
            tableScope,
            cellIndex,
            transform?.x ?? 0,
            transition,
            isDragging,
          )}
        </style>
      )}
      <div className="flex min-w-0 items-center gap-1.5">
        <GripVertical
          aria-hidden="true"
          className="ml-0.5 size-3.5 shrink-0 text-muted-foreground/40 transition-colors group-hover/head:text-muted-foreground"
        />
        {column.sortable ? (
          <button
            onClick={() => onSort(key)}
            className="flex min-w-0 items-center gap-1 hover:text-foreground"
          >
            <span className="truncate">{column.label}</span>
            {sortKey === column.key &&
              (sortDirection === "asc" ? (
                <ChevronUp className="size-3 shrink-0" />
              ) : (
                <ChevronDown className="size-3 shrink-0" />
              ))}
          </button>
        ) : (
          <span className="truncate">{column.label}</span>
        )}
      </div>
      {onResize && (
        <div
          role="separator"
          aria-orientation="vertical"
          aria-label={resizeLabel}
          title={resizeLabel}
          onPointerDown={startResize}
          onClick={(e) => e.stopPropagation()}
          onDoubleClick={autoFit}
          className="absolute inset-y-0 -right-1.5 z-10 w-3 cursor-col-resize touch-none transition-colors hover:bg-primary/15 data-[resizing]:bg-primary/15 after:absolute after:inset-y-2 after:left-1/2 after:w-px after:-translate-x-1/2 after:bg-border after:transition-all hover:after:inset-y-0 hover:after:w-0.5 hover:after:bg-primary data-[resizing]:after:inset-y-0 data-[resizing]:after:w-0.5 data-[resizing]:after:bg-primary"
        />
      )}
    </TableHead>
  );
}

export function columnDragCss(
  scope: string,
  cellIndex: number,
  x: number,
  transition: string | undefined,
  isDragging: boolean,
): string {
  // :not([aria-hidden]) skips the virtualizer's spacer rows, whose single
  // cell can be thousands of pixels tall.
  const cells = `[data-table-scope="${scope}"] tr:not([aria-hidden]) > :nth-child(${cellIndex})`;
  if (!isDragging) {
    // Neighbours only move when the drop target changes, then animate.
    return `${cells} { transform: translate3d(${x}px, 0, 0); transition: ${transition ?? "none"}; }`;
  }
  // The lifted column follows the pointer through a custom property set on
  // the table container, so this rule's text stays the same on every move
  // and the stylesheet isn't re-parsed per frame. Shadow blur only on the
  // header cell: a blurred shadow on every body cell is the costly part.
  const header = `[data-table-scope="${scope}"] thead tr > :nth-child(${cellIndex})`;
  return `${cells} { transform: translate3d(var(--column-drag-x, 0px), 0, 0);
    will-change: transform; position: relative; z-index: 5;
    background-color: color-mix(in oklab, var(--primary) 7%, var(--background));
    box-shadow: inset 1px 0 0 color-mix(in oklab, var(--primary) 45%, transparent),
      inset -1px 0 0 color-mix(in oklab, var(--primary) 45%, transparent); }
  ${header} { box-shadow: inset 1px 0 0 color-mix(in oklab, var(--primary) 45%, transparent),
      inset -1px 0 0 color-mix(in oklab, var(--primary) 45%, transparent),
      0 6px 16px -6px rgb(0 0 0 / 0.5); }`;
}

/**
 * Width that shows a column's header label and every rendered cell in full.
 * Call it while the column is squeezed narrow, so the content overflows and
 * scrollWidth reports how much room it really needs.
 */
export function measureContentWidth(
  th: HTMLElement,
  table: HTMLTableElement,
  cellIndex: number,
): number {
  const thStyle = getComputedStyle(th);
  // Header: the label row plus the cell padding. th.scrollWidth would also
  // count the resize handle, which sticks out past the edge.
  const labelRow = th.querySelector<HTMLElement>(
    ":scope > div:not([role='separator'])",
  );
  const label = th.querySelector<HTMLElement>(".truncate");
  let fit =
    (parseFloat(thStyle.paddingLeft) || 0) +
    (parseFloat(thStyle.paddingRight) || 0) +
    (labelRow?.scrollWidth ?? 0) +
    (label ? label.scrollWidth - label.clientWidth : 0);

  const cells = Array.from(
    table.querySelectorAll<HTMLTableCellElement>(
      `tbody tr > td:nth-child(${cellIndex})`,
    ),
  ).filter((td) => td.colSpan === 1); // skip virtualizer spacer rows
  // Cells of one column share their padding: one style read per column.
  const padEnd = cells[0]
    ? parseFloat(getComputedStyle(cells[0]).paddingRight) || 0
    : 0;
  cells.forEach((td) => {
    let inner = 0;
    td.querySelectorAll<HTMLElement>("*").forEach((el) => {
      inner = Math.max(inner, el.scrollWidth - el.clientWidth);
    });
    // Overflowing inline content's scrollWidth leaves out the end padding
    // (that put an ellipsis right after fitted badges); content that fits
    // already includes it.
    const overflows = td.scrollWidth > td.clientWidth;
    fit = Math.max(fit, td.scrollWidth + inner + (overflows ? padEnd : 0));
  });
  return Math.ceil(fit) + 2;
}

/** Width a column needs so none of its rendered badges/pills is cut off. */
export function measureBadgeWidth(
  table: HTMLTableElement,
  cellIndex: number,
): number {
  let min = 0;
  table
    .querySelectorAll<HTMLTableCellElement>(
      `tbody tr:not([aria-hidden]) > td:nth-child(${cellIndex})`,
    )
    .forEach((td) => {
      const left = td.getBoundingClientRect().left;
      const pad = parseFloat(getComputedStyle(td).paddingRight) || 0;
      td.querySelectorAll<HTMLElement>(
        '[data-slot="badge"], .rounded-full',
      ).forEach((el) => {
        // Only text pills: usage-bar tracks are rounded-full too, but span
        // the whole cell and would pin the column at its current width.
        if (!el.textContent?.trim()) return;
        const display = getComputedStyle(el).display;
        if (display && !display.startsWith("inline")) return;
        min = Math.max(min, el.getBoundingClientRect().right - left + pad);
      });
    });
  return Math.ceil(min);
}

const classWidthCache = new Map<string, number>();

/** Pixel width of a Tailwind width class such as "w-44"; 0 if none. Cached:
 * the probe forces a reflow, and measuring runs once per column. */
export function measureClassWidth(className: string | undefined): number {
  if (!className) return 0;
  const cached = classWidthCache.get(className);
  if (cached !== undefined) return cached;
  const probe = document.createElement("div");
  probe.className = className;
  probe.style.cssText = "position:absolute;visibility:hidden;";
  document.body.appendChild(probe);
  const width = probe.offsetWidth;
  probe.remove();
  // Don't cache a 0 from a detached/unstyled document (e.g. before CSS loads).
  if (width > 0) classWidthCache.set(className, width);
  return width;
}

/**
 * Freeze every column of the header row at its current width under fixed
 * layout, so content-sized tables don't reflow while one column changes.
 * `release` hands the table back to React's classes (table-fixed + filler).
 */
function freezeColumns(th: HTMLElement) {
  const table = th.closest("table");
  const heads = Array.from(
    th.parentElement?.querySelectorAll<HTMLElement>("th[data-column-key]") ?? [],
  );
  const previous = heads.map((h) => h.style.width);
  const frozen = heads.map((h) => h.offsetWidth);
  heads.forEach((h, i) => (h.style.width = `${frozen[i]}px`));
  // Restore, not clear: React may own an inline min-width on the table.
  const saved = table
    ? {
        tableLayout: table.style.tableLayout,
        minWidth: table.style.minWidth,
        width: table.style.width,
      }
    : null;
  if (table) {
    table.style.tableLayout = "fixed";
    table.style.minWidth = "0";
  }
  const release = () => {
    if (table && saved) Object.assign(table.style, saved);
  };
  return { table, heads, previous, release };
}
