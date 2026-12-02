"use client";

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
  onResize?: (key: string, width: number | null) => void;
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

  const startResize = (e: React.PointerEvent<HTMLDivElement>) => {
    // Keep the pointerdown away from the dnd-kit listeners on the <th>.
    e.stopPropagation();
    e.preventDefault();
    const handle = e.currentTarget;
    const th = handle.parentElement as HTMLElement;
    const table = th.closest("table");
    // Freeze every column at its current width under fixed layout, so tables
    // that were content-sized don't reflow while one column is dragged.
    const heads = Array.from(
      th.parentElement?.querySelectorAll<HTMLElement>("th[data-column-key]") ??
        [],
    );
    const previous = heads.map((h) => h.style.width);
    const frozen = heads.map((h) => h.offsetWidth);
    heads.forEach((h, i) => (h.style.width = `${frozen[i]}px`));
    const startTableWidth = table?.offsetWidth ?? 0;
    if (table) {
      table.style.tableLayout = "fixed";
      table.style.minWidth = "0";
    }
    // Columns that must never clip (action buttons, badges) can't shrink below
    // the width the view designed for them.
    const minWidth = column.noTruncate
      ? Math.max(MIN_COLUMN_WIDTH, measureClassWidth(column.width))
      : MIN_COLUMN_WIDTH;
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
      if (next !== startWidth) onResize?.(key, next);
      else heads.forEach((h, i) => (h.style.width = previous[i]));
      delete handle.dataset.resizing;
      document.body.classList.remove("cursor-col-resize");
      // React's classes (table-fixed + filler column) take over from here.
      if (table) {
        table.style.tableLayout = "";
        table.style.minWidth = "";
        table.style.width = "";
      }
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
    handle.addEventListener("pointercancel", up);
  };

  return (
    <TableHead
      ref={setNodeRef}
      data-column-key={key}
      {...listeners}
      style={{ width }}
      className={cn(
        "group/head relative pr-4 text-xs font-medium tracking-wider bg-background cursor-grab select-none",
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
          onDoubleClick={() => onResize(key, null)}
          className="absolute inset-y-0 -right-1.5 z-10 w-3 cursor-col-resize touch-none transition-colors hover:bg-primary/15 data-[resizing]:bg-primary/15 after:absolute after:inset-y-2 after:left-1/2 after:w-px after:-translate-x-1/2 after:bg-border after:transition-all hover:after:inset-y-0 hover:after:w-0.5 hover:after:bg-primary data-[resizing]:after:inset-y-0 data-[resizing]:after:w-0.5 data-[resizing]:after:bg-primary"
        />
      )}
    </TableHead>
  );
}

function columnDragCss(
  scope: string,
  cellIndex: number,
  x: number,
  transition: string | undefined,
  isDragging: boolean,
): string {
  const cells = `[data-table-scope="${scope}"] tr > :nth-child(${cellIndex})`;
  const base = `transform: translate3d(${x}px, 0, 0); transition: ${transition ?? "none"}; will-change: transform;`;
  if (!isDragging) return `${cells} { ${base} }`;
  // The lifted column: opaque so it covers its neighbours, tinted, with
  // edges, and above the other cells.
  return `${cells} { ${base} position: relative; z-index: 5;
    background-color: color-mix(in oklab, var(--primary) 7%, var(--background));
    box-shadow: inset 1px 0 0 color-mix(in oklab, var(--primary) 45%, transparent),
      inset -1px 0 0 color-mix(in oklab, var(--primary) 45%, transparent),
      0 0 18px -4px rgb(0 0 0 / 0.45); }`;
}

/** Pixel width of a Tailwind width class such as "w-44"; 0 if none. */
function measureClassWidth(className: string | undefined): number {
  if (!className) return 0;
  const probe = document.createElement("div");
  probe.className = className;
  probe.style.cssText = "position:absolute;visibility:hidden;";
  document.body.appendChild(probe);
  const width = probe.offsetWidth;
  probe.remove();
  return width;
}
