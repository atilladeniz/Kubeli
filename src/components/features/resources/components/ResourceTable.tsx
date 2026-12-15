"use client";

import {
  memo,
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import {
  DndContext,
  PointerSensor,
  closestCenter,
  useSensor,
  useSensors,
  type DragEndEvent,
} from "@dnd-kit/core";
import {
  SortableContext,
  horizontalListSortingStrategy,
} from "@dnd-kit/sortable";
import { restrictToHorizontalAxis } from "@dnd-kit/modifiers";
import { useTranslations } from "next-intl";
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuSeparator,
  ContextMenuSub,
  ContextMenuSubContent,
  ContextMenuSubTrigger,
  ContextMenuTrigger,
} from "@/components/ui/context-menu";
import { cn } from "@/lib/utils";
import { getNamespaceColor } from "@/lib/utils/colors";
import { Eye, FileText } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import type { Column, ContextMenuItemDef, SortDirection } from "../types";
import { ResourceActionsMenu } from "./ResourceActionsMenu";
import {
  SortableColumnHead,
  measureClassWidth,
  measureContentWidth,
} from "./SortableColumnHead";
import { MIN_COLUMN_WIDTH } from "@/lib/stores/table-columns-store";
import { renderMenuItems, type MenuSlots } from "./menu-items";
import {
  isNavigationKey,
  isTypingTarget,
  nextFocusIndex,
  reconcileFocusIndex,
} from "./table-navigation";

const contextMenuSlots: MenuSlots = {
  Item: ContextMenuItem,
  Separator: ContextMenuSeparator,
  Sub: ContextMenuSub,
  SubTrigger: ContextMenuSubTrigger,
  SubContent: ContextMenuSubContent,
};

const ROW_HEIGHT = 44;
const FALLBACK_COLUMN_WIDTH = 150;
/** Cap for automatic widths, so one long text (e.g. an event message) can't
 * push the table off screen. A double-click on the edge still fits fully. */
const AUTO_MAX_COLUMN_WIDTH = 360;
/** A saved width this close to the automatic width counts as automatic. */
const AUTO_WIDTH_TOLERANCE = 2;
const MEASURE_DEBOUNCE_MS = 150;
const OVERSCAN = 10;

/** Pinned actions column: 28px buttons, 2px gaps, cell padding. */
function pinnedActionsWidth(buttons: number): number {
  return buttons === 0 ? 0 : 20 + buttons * 28 + (buttons - 1) * 2;
}

interface ResourceTableProps<T> {
  data: T[];
  columns: Column<T>[];
  getRowKey: (item: T) => string;
  getRowClassName?: (item: T) => string;
  getRowNamespace?: (item: T) => string;
  onRowClick?: (item: T) => void;
  onViewDetails?: (item: T) => void;
  onViewLogs?: (item: T) => void;
  canViewLogs?: (item: T) => boolean;
  contextMenuItems?: (item: T) => ContextMenuItemDef[];
  sortKey: string | null;
  sortDirection: SortDirection;
  onSort: (key: string) => void;
  /** User-chosen pixel widths per column key; override `column.width`. */
  columnWidths?: Record<string, number>;
  onReorderColumn?: (activeKey: string, overKey: string) => void;
  onColumnWidthsChange?: (widths: Record<string, number>) => void;
  hasBulkActions: boolean;
  selectedKeys: Set<string>;
  allSelected: boolean;
  someSelected: boolean;
  onToggleSelectAll: () => void;
  onToggleSelect: (key: string) => void;
}

interface ResourceTableRowProps<T> {
  item: T;
  itemKey: string;
  /** Index into `data`; read back by the virtualizer via the data-index attribute. */
  dataIndex: number;
  measureRef: (el: HTMLElement | null) => void;
  columns: Column<T>[];
  isSelected: boolean;
  isFocused: boolean;
  namespace?: string;
  rowClassName?: string;
  hasBulkActions: boolean;
  isFixed: boolean;
  hasFiller: boolean;
  onRowClick?: (item: T) => void;
  onViewDetails?: (item: T) => void;
  onViewLogs?: (item: T) => void;
  canViewLogs?: boolean;
  viewDetailsLabel: string;
  viewLogsLabel: string;
  onFocusRow?: (index: number) => void;
  contextMenuItems?: (item: T) => ContextMenuItemDef[];
  onToggleSelect: (key: string) => void;
}

function ResourceTableRowInner<T>({
  item,
  itemKey,
  dataIndex,
  measureRef,
  columns,
  isSelected,
  isFocused,
  namespace,
  rowClassName,
  hasBulkActions,
  isFixed,
  hasFiller,
  onRowClick,
  onViewDetails,
  onViewLogs,
  canViewLogs = true,
  viewDetailsLabel,
  viewLogsLabel,
  onFocusRow,
  contextMenuItems,
  onToggleSelect,
}: ResourceTableRowProps<T>) {
  const [menuOpen, setMenuOpen] = useState(false);
  const namespaceColor = namespace ? getNamespaceColor(namespace) : null;
  const pinnedButtons =
    Number(Boolean(onViewDetails)) +
    Number(Boolean(onViewLogs)) +
    Number(Boolean(contextMenuItems));

  const rowContent = (
    <TableRow
      ref={measureRef}
      data-index={dataIndex}
      id={`row-${itemKey}`}
      data-selected={isSelected || undefined}
      data-focused={isFocused || undefined}
      aria-selected={isFocused}
      onClick={(e) => {
        // Dragging across a cell to copy text ends in a click; don't open the
        // detail drawer for that. Only a selection inside this row counts.
        const selection = window.getSelection();
        if (
          selection &&
          !selection.isCollapsed &&
          e.currentTarget.contains(selection.anchorNode)
        ) {
          return;
        }
        onFocusRow?.(dataIndex);
        onRowClick?.(item);
      }}
      className={cn(
        "group/row",
        onRowClick && "cursor-pointer",
        namespaceColor && "border-l-4",
        namespaceColor?.borderLeft,
        isSelected && "bg-muted/50",
        // The ring sits inside the row: an outline would be clipped by the
        // scroll container on the first and last visible rows.
        isFocused && "bg-accent/40 ring-1 ring-inset ring-primary/60",
        rowClassName
      )}
    >
      {hasBulkActions && (
        <TableCell className="w-8 pl-3">
          <Checkbox
            checked={isSelected}
            onCheckedChange={() => onToggleSelect(itemKey)}
            onClick={(e) => e.stopPropagation()}
            aria-label={`Select ${itemKey}`}
          />
        </TableCell>
      )}
      {columns.map((column) => (
        <TableCell
          key={String(column.key)}
          className={cn(
            "text-sm",
            column.width,
            isFixed && !column.noTruncate && "truncate",
            // A saved width can still be narrower than the content; clip
            // instead of spilling into the next column.
            isFixed && column.noTruncate && "overflow-hidden"
          )}
        >
          {column.render
            ? column.render(item)
            : String(
                (item as Record<string, unknown>)[String(column.key)] ?? "-"
              )}
        </TableCell>
      ))}
      {hasFiller && <TableCell aria-hidden="true" />}
      {pinnedButtons > 0 && (
        <TableCell
          data-pinned-actions="true"
          className="pinned-actions-cell sticky right-0 z-10 border-l border-border/60 text-right"
          style={{ width: pinnedActionsWidth(pinnedButtons) }}
          onClick={(e) => e.stopPropagation()}
        >
          <div className="flex items-center justify-end gap-0.5">
            {onViewDetails && (
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                className="size-7 text-foreground/85 hover:bg-primary/10 hover:text-foreground"
                onClick={() => onViewDetails(item)}
                aria-label={viewDetailsLabel}
                title={viewDetailsLabel}
              >
                <Eye className="size-4" />
              </Button>
            )}
            {onViewLogs && (
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                disabled={!canViewLogs}
                className="size-7 text-blue-500 hover:bg-blue-500/15 hover:text-blue-600 dark:text-blue-400 dark:hover:text-blue-300"
                onClick={() => onViewLogs(item)}
                aria-label={viewLogsLabel}
                title={viewLogsLabel}
              >
                <FileText className="size-4" />
              </Button>
            )}
            {contextMenuItems && (
              <ResourceActionsMenu
                getItems={() => contextMenuItems(item)}
                className="size-7"
              />
            )}
          </div>
        </TableCell>
      )}
    </TableRow>
  );

  if (!contextMenuItems) {
    return rowContent;
  }

  // Lazy context menu: items are only built and mounted once the menu opens,
  // so contextMenuItems(item) is never called during plain row rendering.
  return (
    <ContextMenu onOpenChange={setMenuOpen}>
      <ContextMenuTrigger asChild>{rowContent}</ContextMenuTrigger>
      {menuOpen && (
        <ContextMenuContent className="w-48">
          {renderMenuItems(contextMenuItems(item), contextMenuSlots)}
        </ContextMenuContent>
      )}
    </ContextMenu>
  );
}

const ResourceTableRow = memo(
  ResourceTableRowInner
) as typeof ResourceTableRowInner;

export function ResourceTable<T>({
  data,
  columns,
  getRowKey,
  getRowClassName,
  getRowNamespace,
  onRowClick,
  onViewDetails,
  onViewLogs,
  canViewLogs,
  contextMenuItems,
  sortKey,
  sortDirection,
  onSort,
  columnWidths = {},
  onReorderColumn,
  onColumnWidthsChange,
  hasBulkActions,
  selectedKeys,
  allSelected,
  someSelected,
  onToggleSelectAll,
  onToggleSelect,
}: ResourceTableProps<T>) {
  // Opt out of React Compiler memoization: useVirtualizer returns functions
  // that must not be memoized (react-hooks/incompatible-library).
  "use no memo";

  const t = useTranslations();
  const scrollRef = useRef<HTMLDivElement>(null);
  // Distance keeps a plain click on a header working as click-to-sort.
  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 5 } })
  );
  const headerRowRef = useRef<HTMLTableRowElement>(null);
  // Store every column's current width, not just the dragged one: once the
  // table is fixed layout, unsized columns would otherwise get equal shares.
  // Saved widths of hidden columns are kept: the snapshot only sees the
  // rendered headers.
  // Only widths that differ from the automatic width are stored. A column
  // dragged or double-clicked back to its auto width drops out again, so a
  // layout that matches the default is recognized as the default.
  const handleResizeColumn = (key: string, width: number) => {
    const widths: Record<string, number> = { ...columnWidths, [key]: width };
    for (const [k, w] of Object.entries(widths)) {
      const auto = autoWidths[k];
      if (auto !== undefined && Math.abs(w - auto) <= AUTO_WIDTH_TOLERANCE) {
        delete widths[k];
      }
    }
    onColumnWidthsChange?.(widths);
  };
  const tableScope = useId();

  // A class, not body.style.cursor: globals.css forces `cursor: default
  // !important` on every element, which an inline style can't beat.
  const setDragCursor = (dragging: boolean) => {
    document.body.classList.toggle("cursor-grabbing", dragging);
  };
  // Unmounting mid-gesture (e.g. a tab switch) skips the end callbacks.
  useEffect(
    () => () => {
      document.body.classList.remove("cursor-grabbing", "cursor-col-resize");
    },
    []
  );
  // dnd-kit moves headers by transform only, so nothing in the DOM says a
  // column drag is running; the measuring effect checks this instead.
  const columnDragActiveRef = useRef(false);
  const setColumnDragging = (dragging: boolean) => {
    columnDragActiveRef.current = dragging;
    setDragCursor(dragging);
  };
  const handleColumnDragEnd = ({ active, over }: DragEndEvent) => {
    setColumnDragging(false);
    if (over && active.id !== over.id) {
      onReorderColumn?.(String(active.id), String(over.id));
    }
  };

  // The focused row is an index, not DOM focus: the virtualizer unmounts rows
  // that scroll out of the window, and an unmounted element cannot hold focus.
  const [focusedIndex, setFocusedIndex] = useState<number | null>(null);
  const focusedKeyRef = useRef<string | null>(null);

  const virtualizer = useVirtualizer({
    count: data.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: OVERSCAN,
    // Render a window of rows on the very first pass instead of an empty
    // table until the scroll element has been measured.
    initialRect: { width: 0, height: typeof window === "undefined" ? 0 : window.innerHeight },
    // Rows are not all ROW_HEIGHT tall: cells like PodMetricsCell grow once
    // metrics arrive (usage bar, sparkline). With only the flat estimate the
    // total size is wrong, so scrolling far down lands past the real end and
    // the virtualizer snaps back -- the "jitter". Measuring corrects it.
    // A 0 height means the row isn't laid out yet (detached/hidden, or jsdom);
    // trusting it would make the window grow to hundreds of rows, so keep the
    // estimate until a real height is available.
    measureElement: (el) => el.getBoundingClientRect().height || ROW_HEIGHT,
  });

  // Every column's automatic width: like a double-click on its edge, header
  // and content in full, never cut off. A saved width overrides it. Only the
  // rendered rows can be measured, so this re-runs when the data or the
  // virtual window changes and only ever grows a column, so typing a search
  // or scrolling doesn't make columns jump. A new column set (or new labels,
  // e.g. after a language switch) starts over and is measured before paint;
  // follow-up measurements are debounced, as a watch can fire in bursts.
  const [autoWidths, setAutoWidths] = useState<Record<string, number>>({});
  const columnSignature = columns
    .map((c) => `${String(c.key)}=${c.label}`)
    .join("\u0000");
  // The first rows to render start a new epoch, so they are measured before
  // paint. Otherwise a header-only first render (no data yet, or the
  // virtualizer not knowing its viewport) fixes narrow widths and the real
  // ones only land 150 ms later: the columns visibly jump.
  const hasRenderedRows = virtualizer.getVirtualItems().length > 0;
  const measureEpoch = `${columnSignature}|${hasBulkActions}|${hasRenderedRows}`;
  const measuredEpochRef = useRef<string | null>(null);
  const firstVirtualIndex = virtualizer.getVirtualItems()[0]?.index ?? 0;
  const virtualWindow = Math.floor(firstVirtualIndex / OVERSCAN);
  useLayoutEffect(() => {
    const measure = () => {
      const row = headerRowRef.current;
      const table = row?.closest("table");
      if (!row || !table) return;
      // A resize (freezeColumns sets an inline table layout) or a column
      // drag owns the layout right now; measuring would move columns under
      // the pointer.
      if (table.style.tableLayout || columnDragActiveRef.current) return;
      const measured = measureAutoWidths(
        row,
        table,
        columns,
        hasBulkActions ? 1 : 0
      );
      const fresh = measuredEpochRef.current !== measureEpoch;
      measuredEpochRef.current = measureEpoch;
      setAutoWidths((prev) => {
        if (fresh) return measured;
        const next = { ...prev };
        let grew = false;
        for (const [k, w] of Object.entries(measured)) {
          if (!(w <= (next[k] ?? 0))) {
            next[k] = w;
            grew = true;
          }
        }
        return grew ? next : prev;
      });
    };
    if (measuredEpochRef.current !== measureEpoch) {
      measure();
      return;
    }
    const timer = setTimeout(measure, MEASURE_DEBOUNCE_MS);
    return () => clearTimeout(timer);
    // columns is a new array on most renders; keys and labels are in
    // measureEpoch
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [measureEpoch, data, virtualWindow]);


  // Follow the focused resource through watch updates that reorder or remove
  // rows, so the focus stays on what the user was looking at.
  const rowKeys = data.map(getRowKey);
  const rowKeysSignature = rowKeys.join("\u0000");
  useEffect(() => {
    setFocusedIndex((previous) => {
      const next = reconcileFocusIndex(focusedKeyRef.current, rowKeys, previous);
      focusedKeyRef.current = next === null ? null : rowKeys[next];
      return next;
    });
    // rowKeys is recreated every render; its content is what matters
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [rowKeysSignature]);

  const moveFocus = useCallback(
    (index: number | null) => {
      setFocusedIndex(index);
      focusedKeyRef.current = index === null ? null : rowKeys[index] ?? null;
      if (index !== null) {
        // The row may be outside the virtual window, so scroll before the
        // effect below tries to put DOM focus on it.
        virtualizer.scrollToIndex(index, { align: "auto" });
      }
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [rowKeysSignature, virtualizer]
  );

  const handleKeyDown = useCallback(
    (event: React.KeyboardEvent<HTMLDivElement>) => {
      if (isTypingTarget(event.target)) return;
      // Enter/Space on a pinned action button or its menu must activate that
      // control, not open the focused row.
      if (
        event.target instanceof Element &&
        event.target.closest("[data-pinned-actions], [role='menu']")
      ) {
        return;
      }

      if (isNavigationKey(event.key)) {
        const next = nextFocusIndex(event.key, focusedIndex, data.length);
        if (next === null) return;
        event.preventDefault();
        moveFocus(next);
        return;
      }

      if (event.key === "Enter" && focusedIndex !== null && onRowClick) {
        const item = data[focusedIndex];
        if (!item) return;
        event.preventDefault();
        onRowClick(item);
      }
    },
    [data, focusedIndex, moveFocus, onRowClick]
  );

  const virtualRows = virtualizer.getVirtualItems();
  const paddingTop = virtualRows.length > 0 ? virtualRows[0].start : 0;
  const paddingBottom =
    virtualRows.length > 0
      ? virtualizer.getTotalSize() - virtualRows[virtualRows.length - 1].end
      : 0;
  // Fixed layout (stable columns, no scroll jitter) whenever widths exist:
  // declared by the view, saved by the user, or measured (autoWidths).
  const hasFixedWidths =
    columns.some((c) => c.width) ||
    Object.keys(columnWidths).length > 0 ||
    Object.keys(autoWidths).length > 0;
  // The filler takes whatever space the columns don't use, like the empty
  // area right of the last column in a spreadsheet. Columns then sit at
  // exactly their auto or saved width, which is what makes "same as the
  // default" detectable, and narrowing one never stretches the others.
  // The last column without a declared or saved width (e.g. an event
  // message) takes the leftover space, as before automatic widths existed;
  // the table's min-width keeps it at least at its automatic width. Only
  // when every column has a width does an empty filler take the rest.
  const flexKey = [...columns]
    .reverse()
    .map((c) => String(c.key))
    .find(
      (k) =>
        !columns.find((c) => String(c.key) === k)?.width &&
        columnWidths[k] === undefined
    );
  const actionsColWidth = pinnedActionsWidth(
    Number(Boolean(onViewDetails)) +
      Number(Boolean(onViewLogs)) +
      Number(Boolean(contextMenuItems))
  );
  const hasPinnedActions = actionsColWidth > 0;
  const hasFiller = hasFixedWidths && flexKey === undefined;
  const tableMinWidth =
    flexKey !== undefined && Object.keys(autoWidths).length > 0
      ? columns.reduce(
          (sum, c) =>
            sum +
            (columnWidths[String(c.key)] ?? autoWidths[String(c.key)] ?? 0),
          (hasBulkActions ? 32 : 0) + actionsColWidth
        )
      : undefined;
  const columnCount =
    columns.length +
    (hasBulkActions ? 1 : 0) +
    (hasPinnedActions ? 1 : 0) +
    (hasFiller ? 1 : 0);

  return (
    // overscroll-none kills the elastic bounce that left ghost rows above/below
    // the sticky header. The horizontal jitter is fixed at the source: columns
    // carry fixed widths so their content (e.g. the variable action buttons)
    // can't renegotiate widths as rows scroll through the virtual window.
    <div
      ref={scrollRef}
      data-table-scope={tableScope}
      className="h-full overflow-auto overscroll-none focus:outline-none"
      // The container holds the tab stop, not the rows: with virtualization a
      // per-row tabIndex would put thousands of stops in the tab order.
      tabIndex={0}
      role="grid"
      aria-rowcount={data.length}
      aria-activedescendant={
        focusedIndex !== null && rowKeys[focusedIndex]
          ? `row-${rowKeys[focusedIndex]}`
          : undefined
      }
      onKeyDown={handleKeyDown}
    >
      {/* table-fixed only when columns declare widths: widths then come from the
          headers, not per-row content, so variable action buttons can't jitter
          the layout sideways while scrolling. Without declared or saved widths
          the columns get measured content widths (autoWidths), so in practice
          every table is fixed layout. */}
      <DndContext
        sensors={sensors}
        collisionDetection={closestCenter}
        modifiers={[restrictToHorizontalAxis]}
        onDragStart={() => setColumnDragging(true)}
        onDragCancel={() => setColumnDragging(false)}
        onDragEnd={handleColumnDragEnd}
      >
      <Table
        className={cn("w-full", hasFixedWidths && "min-w-max table-fixed")}
        style={tableMinWidth ? { minWidth: tableMinWidth } : undefined}
      >
        {/* translate-z-0: force the sticky header onto its own GPU layer so
            virtual rows scrolling under it don't leave repaint ghosts in
            WebKit. */}
        <TableHeader className="sticky top-0 z-20 bg-background [transform:translateZ(0)]">
          <TableRow ref={headerRowRef}>
            {hasBulkActions && (
              <TableHead className="w-8 bg-background pl-3.5">
                <Checkbox
                  checked={
                    someSelected
                      ? allSelected
                        ? true
                        : "indeterminate"
                      : false
                  }
                  onCheckedChange={onToggleSelectAll}
                  aria-label="Select all"
                />
              </TableHead>
            )}
            <SortableContext
              items={columns.map((c) => String(c.key))}
              strategy={horizontalListSortingStrategy}
            >
              {columns.map((column, index) => (
                <SortableColumnHead
                  tableScope={tableScope}
                  cellIndex={index + 1 + (hasBulkActions ? 1 : 0)}
                  key={String(column.key)}
                  column={column}
                  width={
                    String(column.key) === flexKey
                      ? undefined
                      : columnWidths[String(column.key)] ??
                    autoWidths[String(column.key)] ??
                    // Not measured yet (first frame): keep unsized columns
                    // from collapsing next to the filler.
                    (hasFiller && !column.width ? FALLBACK_COLUMN_WIDTH : undefined)
                  }
                  sortKey={sortKey}
                  sortDirection={sortDirection}
                  onSort={onSort}
                  onResize={onColumnWidthsChange ? handleResizeColumn : undefined}
                  resizeLabel={t("resourceList.resizeColumn")}
                />
              ))}
            </SortableContext>
            {hasFiller && <TableHead aria-hidden="true" className="bg-background" />}
            {hasPinnedActions && (
              <TableHead
                data-pinned-actions="true"
                className="pinned-actions-cell sticky right-0 z-30 border-l border-border/60"
                style={{ width: actionsColWidth }}
              />
            )}
          </TableRow>
        </TableHeader>
        <TableBody>
          {paddingTop > 0 && (
            <tr aria-hidden="true">
              <td
                colSpan={columnCount}
                className="virtual-row-skeleton"
                style={{ height: paddingTop, padding: 0, border: 0 }}
              />
            </tr>
          )}
          {virtualRows.map((virtualRow) => {
            const item = data[virtualRow.index];
            const itemKey = getRowKey(item);
            return (
              <ResourceTableRow
                key={itemKey}
                dataIndex={virtualRow.index}
                measureRef={virtualizer.measureElement}
                item={item}
                itemKey={itemKey}
                columns={columns}
                isSelected={selectedKeys.has(itemKey)}
                isFocused={virtualRow.index === focusedIndex}
                namespace={getRowNamespace?.(item)}
                rowClassName={getRowClassName?.(item)}
                hasBulkActions={hasBulkActions}
                isFixed={hasFixedWidths}
                hasFiller={hasFiller}
                onRowClick={onRowClick}
                onViewDetails={onViewDetails}
                onViewLogs={onViewLogs}
                canViewLogs={canViewLogs ? canViewLogs(item) : true}
                viewDetailsLabel={t("common.viewDetails")}
                viewLogsLabel={t("logs.viewLogs")}
                onFocusRow={moveFocus}
                contextMenuItems={contextMenuItems}
                onToggleSelect={onToggleSelect}
              />
            );
          })}
          {paddingBottom > 0 && (
            <tr aria-hidden="true">
              <td
                colSpan={columnCount}
                className="virtual-row-skeleton"
                style={{ height: paddingBottom, padding: 0, border: 0 }}
              />
            </tr>
          )}
        </TableBody>
      </Table>
      </DndContext>
    </div>
  );
}

/**
 * Content widths for every column: squeeze all of them under fixed layout,
 * measure, then hand the table back untouched.
 */
function measureAutoWidths<T>(
  row: HTMLTableRowElement,
  table: HTMLTableElement,
  columns: Column<T>[],
  leadingCells: number
): Record<string, number> {
  const heads = Array.from(
    row.querySelectorAll<HTMLElement>("th[data-column-key]")
  );
  const previous = heads.map((h) => h.style.width);
  const { tableLayout, width, minWidth } = table.style;
  // Squeezing shrinks the scroll area and the browser clamps scrollLeft;
  // without this a table scrolled sideways jumps back on every update.
  const scroller = table.parentElement;
  const scrollLeft = scroller?.scrollLeft ?? 0;
  const scrollTop = scroller?.scrollTop ?? 0;
  table.style.tableLayout = "fixed";
  table.style.width = "1px";
  table.style.minWidth = "0";
  heads.forEach((h) => (h.style.width = `${MIN_COLUMN_WIDTH}px`));

  const widths: Record<string, number> = {};
  columns.forEach((column, i) => {
    const th = heads[i];
    if (!th) return;
    // The view's declared width stays a floor: metric cells grow once their
    // data arrives, after this measurement.
    const floor = Math.max(MIN_COLUMN_WIDTH, measureClassWidth(column.width));
    const content = Math.min(
      AUTO_MAX_COLUMN_WIDTH,
      measureContentWidth(th, table, i + 1 + leadingCells)
    );
    widths[String(column.key)] = Math.max(floor, content);
  });

  heads.forEach((h, i) => (h.style.width = previous[i]));
  Object.assign(table.style, { tableLayout, width, minWidth });
  if (scroller) {
    scroller.scrollLeft = scrollLeft;
    scroller.scrollTop = scrollTop;
  }
  return widths;
}
