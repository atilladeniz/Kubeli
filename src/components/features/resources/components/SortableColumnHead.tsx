"use client";

import { useSortable } from "@dnd-kit/sortable";
import { ChevronDown, ChevronUp } from "lucide-react";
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
}

export function SortableColumnHead<T>({
  column,
  width,
  sortKey,
  sortDirection,
  onSort,
  onResize,
  resizeLabel,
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
      th.parentElement?.querySelectorAll<HTMLElement>("th[data-column-key]") ?? []
    );
    const previous = heads.map((h) => h.style.width);
    const frozen = heads.map((h) => h.offsetWidth);
    heads.forEach((h, i) => (h.style.width = `${frozen[i]}px`));
    const startTableWidth = table?.offsetWidth ?? 0;
    if (table) {
      table.style.tableLayout = "fixed";
      table.style.minWidth = "0";
    }
    const startX = e.clientX;
    const startWidth = th.offsetWidth;
    let next = startWidth;
    handle.setPointerCapture(e.pointerId);
    // Resize the DOM directly while dragging; commit once on release so the
    // persisted store isn't written on every pointermove. The table width
    // moves with the column, or fixed layout would spread the difference
    // over the other columns and the edge would drift from the pointer.
    const move = (ev: PointerEvent) => {
      next = Math.max(MIN_COLUMN_WIDTH, startWidth + ev.clientX - startX);
      th.style.width = `${next}px`;
      if (table) table.style.width = `${startTableWidth + next - startWidth}px`;
    };
    const up = () => {
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", up);
      handle.removeEventListener("pointercancel", up);
      if (next !== startWidth) onResize?.(key, next);
      else heads.forEach((h, i) => (h.style.width = previous[i]));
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
      style={{
        width,
        transform: transform ? `translate3d(${transform.x}px, 0, 0)` : undefined,
        transition,
      }}
      className={cn(
        "relative text-xs font-medium tracking-wider bg-background cursor-grab select-none",
        column.width,
        isDragging && "z-30 cursor-grabbing opacity-80 shadow-md"
      )}
    >
      {column.sortable ? (
        <button
          onClick={() => onSort(key)}
          className="flex items-center gap-1 hover:text-foreground"
        >
          {column.label}
          {sortKey === column.key &&
            (sortDirection === "asc" ? (
              <ChevronUp className="size-3" />
            ) : (
              <ChevronDown className="size-3" />
            ))}
        </button>
      ) : (
        column.label
      )}
      {onResize && (
        <div
          role="separator"
          aria-orientation="vertical"
          aria-label={resizeLabel}
          title={resizeLabel}
          onPointerDown={startResize}
          onClick={(e) => e.stopPropagation()}
          onDoubleClick={() => onResize(key, null)}
          className="absolute inset-y-0 right-0 w-2 cursor-col-resize touch-none after:absolute after:inset-y-2 after:right-0.5 after:w-px after:bg-border hover:after:bg-primary"
        />
      )}
    </TableHead>
  );
}
