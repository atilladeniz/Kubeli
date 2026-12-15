import { fireEvent, render } from "@testing-library/react";
import { ResourceTable } from "../ResourceTable";
import {
  columnDragCss,
  measureBadgeWidth,
  measureContentWidth,
} from "../SortableColumnHead";
import type { Column, ContextMenuItemDef } from "../../types";

jest.mock("next-intl", () => ({
  useTranslations: () => (key: string) => key,
}));

interface Item {
  name: string;
  status: string;
}

const columns: Column<Item>[] = [
  { key: "name", label: "Name" },
  { key: "status", label: "Status" },
];

const makeItems = (count: number): Item[] =>
  Array.from({ length: count }, (_, i) => ({
    name: `pod-${i}`,
    status: "Running",
  }));

const baseProps = {
  columns,
  getRowKey: (item: Item) => item.name,
  sortKey: null,
  sortDirection: "asc" as const,
  onSort: jest.fn(),
  hasBulkActions: false,
  selectedKeys: new Set<string>(),
  allSelected: false,
  someSelected: false,
  onToggleSelectAll: jest.fn(),
  onToggleSelect: jest.fn(),
};

const dataRows = (container: HTMLElement) =>
  container.querySelectorAll("tbody tr[data-slot='table-row']");

beforeEach(() => {
  // jsdom gives every element zero size, so the virtualizer would render
  // nothing. Pretend the scroll container is 600px tall (virtual-core
  // measures the scroll element via offsetWidth/offsetHeight).
  jest
    .spyOn(HTMLElement.prototype, "offsetHeight", "get")
    .mockReturnValue(600);
  jest
    .spyOn(HTMLElement.prototype, "offsetWidth", "get")
    .mockReturnValue(800);
});

afterEach(() => {
  jest.restoreAllMocks();
});

describe("ResourceTable virtualization", () => {
  it("renders only a small window of a 1000-row dataset", () => {
    const { container } = render(
      <ResourceTable {...baseProps} data={makeItems(1000)} />
    );

    const rows = dataRows(container);
    expect(rows.length).toBeGreaterThan(0);
    expect(rows.length).toBeLessThan(100);

    // First row is visible, off-screen tail is not mounted.
    expect(container.textContent).toContain("pod-0");
    expect(container.textContent).not.toContain("pod-999");
  });

  it("renders the correct cell content for visible rows", () => {
    const { container } = render(
      <ResourceTable {...baseProps} data={makeItems(3)} />
    );

    const rows = dataRows(container);
    expect(rows).toHaveLength(3);
    const cells = rows[1].querySelectorAll("td");
    expect(cells[0].textContent).toBe("pod-1");
    expect(cells[1].textContent).toBe("Running");
  });

  // Regression: contextMenuItems(item) used to be called for every row on
  // every render, building the full menu definition array eagerly. The menu
  // must now be built lazily, only when a row's context menu opens.
  it("does not build context menu items during initial render", () => {
    const contextMenuItems = jest.fn(
      (item: Item): ContextMenuItemDef[] => [
        { label: `Delete ${item.name}`, onClick: jest.fn() },
      ]
    );

    render(
      <ResourceTable
        {...baseProps}
        data={makeItems(1000)}
        contextMenuItems={contextMenuItems}
      />
    );

    expect(contextMenuItems).not.toHaveBeenCalled();
  });

  // Regression: rows were sized by the flat ROW_HEIGHT estimate only. Rows
  // whose real height differs (PodMetricsCell grows a usage bar and sparkline
  // once metrics arrive) made getTotalSize() wrong, so scrolling to the bottom
  // overshot the real end and snapped back -- visible as jitter. Every row must
  // carry a data-index so the virtualizer can measure it and correct the size.
  it("marks every rendered row with its data index for measurement", () => {
    const { container } = render(
      <ResourceTable {...baseProps} data={makeItems(1000)} />
    );

    const rows = dataRows(container);
    expect(rows.length).toBeGreaterThan(0);

    const indices = Array.from(rows, (row) =>
      row.getAttribute("data-index")
    );
    expect(indices.every((i) => i !== null)).toBe(true);

    // Indices are the real positions in `data`, contiguous and ascending --
    // measurements would be attributed to the wrong rows otherwise.
    const numeric = indices.map(Number);
    expect(numeric).toEqual(
      Array.from({ length: numeric.length }, (_, i) => numeric[0] + i)
    );
  });

  it("sizes every column to its content when no widths are saved", () => {
    // Regression: content-sized defaults cut off headers like "AGE" with
    // its sort chevron; columns now start out like an auto-fit.
    const { container } = render(<ResourceTable {...baseProps} data={makeItems(3)} />);
    const table = container.querySelector("table")!;
    expect(table.className).toContain("table-fixed");
    const th = (key: string) =>
      container.querySelector<HTMLElement>(`th[data-column-key="${key}"]`)!;
    expect(parseInt(th("name").style.width, 10)).toBeGreaterThan(0);
    // The last column without a declared width takes the leftover space
    // (like the event message did before); the table's min-width keeps it
    // at least at its automatic width.
    expect(th("status").style.width).toBe("");
    expect(parseInt(table.style.minWidth, 10)).toBeGreaterThan(0);
  });
});

describe("ResourceTable pinned actions", () => {
  // Regression: the pinned column replaced the actions menu, so views with
  // only row actions (Events, Leases) lost every visible action.
  it("shows the actions menu when a view only has context menu items", () => {
    const { container } = render(
      <ResourceTable
        {...baseProps}
        data={makeItems(2)}
        contextMenuItems={() => [{ label: "Delete", onClick: jest.fn() }]}
      />
    );
    const cells = container.querySelectorAll("td[data-pinned-actions]");
    expect(cells.length).toBe(2);
    expect(cells[0].querySelector("button[aria-label='Actions']")).not.toBeNull();
  });

  it("lets Enter on a pinned button act on that button, not the focused row", () => {
    const onRowClick = jest.fn();
    const onViewLogs = jest.fn();
    const { container } = render(
      <ResourceTable
        {...baseProps}
        data={makeItems(3)}
        onRowClick={onRowClick}
        onViewLogs={onViewLogs}
      />
    );
    const grid = container.querySelector<HTMLElement>("[tabindex='0']")!;
    fireEvent.keyDown(grid, { key: "ArrowDown" });
    const logsButton = container.querySelector<HTMLElement>(
      "td[data-pinned-actions] button[aria-label='logs.viewLogs']"
    )!;
    fireEvent.keyDown(logsButton, { key: "Enter" });
    expect(onRowClick).not.toHaveBeenCalled();
  });
});

describe("ResourceTable first paint", () => {
  afterEach(() => {
    jest.useRealTimers();
  });

  it("sizes columns from real rows before the first paint", () => {
    // Regression: the first pass rendered no rows (the virtualizer had not
    // measured its viewport yet), so columns were sized from the header
    // alone and only widened 150 ms later -- a visible jump.
    jest.useFakeTimers();
    jest
      .spyOn(HTMLElement.prototype, "scrollWidth", "get")
      .mockImplementation(function (this: HTMLElement) {
        return this.tagName === "TD" && this.textContent?.startsWith("pod-")
          ? 300
          : 0;
      });

    const { container } = render(
      <ResourceTable {...baseProps} data={makeItems(20)} />
    );

    const nameHead = container.querySelector<HTMLElement>(
      'th[data-column-key="name"]'
    )!;
    // No timers advanced: this is the width the user sees on first paint.
    expect(parseInt(nameHead.style.width, 10)).toBeGreaterThanOrEqual(300);
  });
});

describe("ResourceTable text selection", () => {
  afterEach(() => window.getSelection()?.removeAllRanges());

  const selectText = (el: Element) => {
    const range = document.createRange();
    range.selectNodeContents(el);
    const selection = window.getSelection()!;
    selection.removeAllRanges();
    selection.addRange(range);
  };

  const renderTable = () => {
    const onRowClick = jest.fn();
    const { container } = render(
      <ResourceTable {...baseProps} data={makeItems(3)} onRowClick={onRowClick} />
    );
    return { onRowClick, rows: dataRows(container) };
  };

  it("does not open the row when text inside it is selected", () => {
    const { onRowClick, rows } = renderTable();
    selectText(rows[0].querySelector("td")!);
    fireEvent.click(rows[0]);
    expect(onRowClick).not.toHaveBeenCalled();
  });

  it("still opens a row when the selection is elsewhere", () => {
    const { onRowClick, rows } = renderTable();
    selectText(rows[0].querySelector("td")!);
    fireEvent.click(rows[1]);
    expect(onRowClick).toHaveBeenCalledWith({ name: "pod-1", status: "Running" });
  });

  it("opens the row on a plain click", () => {
    const { onRowClick, rows } = renderTable();
    fireEvent.click(rows[0]);
    expect(onRowClick).toHaveBeenCalledWith({ name: "pod-0", status: "Running" });
  });
});

describe("ResourceTable keyboard navigation", () => {
  const grid = (container: HTMLElement) =>
    container.querySelector("[role='grid']") as HTMLElement;

  const focusedRow = (container: HTMLElement) =>
    container.querySelector("tbody tr[data-focused]") as HTMLElement | null;

  const press = (container: HTMLElement, key: string) =>
    fireEvent.keyDown(grid(container), { key });

  it("exposes the grid as a single tab stop", () => {
    const { container } = render(<ResourceTable {...baseProps} data={makeItems(5)} />);

    expect(grid(container)).toHaveAttribute("tabindex", "0");
    // Per-row tab stops would put thousands of entries in the tab order
    const rowTabStops = container.querySelectorAll("tbody tr[tabindex]");
    expect(rowTabStops).toHaveLength(0);
  });

  it("enters at the first row and steps with the arrow keys", () => {
    const { container } = render(<ResourceTable {...baseProps} data={makeItems(5)} />);

    expect(focusedRow(container)).toBeNull();

    press(container, "ArrowDown");
    expect(focusedRow(container)?.textContent).toContain("pod-0");

    press(container, "ArrowDown");
    expect(focusedRow(container)?.textContent).toContain("pod-1");

    press(container, "ArrowUp");
    expect(focusedRow(container)?.textContent).toContain("pod-0");
  });

  it("does not move past the first row", () => {
    const { container } = render(<ResourceTable {...baseProps} data={makeItems(5)} />);

    press(container, "ArrowDown");
    press(container, "ArrowUp");
    press(container, "ArrowUp");
    expect(focusedRow(container)?.textContent).toContain("pod-0");
  });

  it("jumps to the first row with Home", () => {
    const { container } = render(<ResourceTable {...baseProps} data={makeItems(20)} />);

    press(container, "ArrowDown");
    press(container, "ArrowDown");
    press(container, "ArrowDown");
    press(container, "Home");
    expect(focusedRow(container)?.textContent).toContain("pod-0");
  });

  it("points aria-activedescendant at the focused row", () => {
    const { container } = render(<ResourceTable {...baseProps} data={makeItems(5)} />);

    press(container, "ArrowDown");
    const active = grid(container).getAttribute("aria-activedescendant");
    expect(active).toBe("row-pod-0");
    expect(focusedRow(container)).toHaveAttribute("id", active!);
  });

  it("opens the focused row with Enter", () => {
    const onRowClick = jest.fn();
    const { container } = render(
      <ResourceTable {...baseProps} data={makeItems(5)} onRowClick={onRowClick} />
    );

    press(container, "Enter");
    expect(onRowClick).not.toHaveBeenCalled();

    press(container, "ArrowDown");
    press(container, "ArrowDown");
    press(container, "Enter");
    expect(onRowClick).toHaveBeenCalledWith({ name: "pod-1", status: "Running" });
  });

  it("ignores the keys while the user is typing", () => {
    const onRowClick = jest.fn();
    const { container } = render(
      <ResourceTable {...baseProps} data={makeItems(5)} onRowClick={onRowClick} />
    );

    const input = document.createElement("input");
    grid(container).appendChild(input);

    fireEvent.keyDown(input, { key: "ArrowDown" });
    expect(focusedRow(container)).toBeNull();

    fireEvent.keyDown(input, { key: "Enter" });
    expect(onRowClick).not.toHaveBeenCalled();
  });

  it("focuses the row that was clicked", () => {
    const onRowClick = jest.fn();
    const { container } = render(
      <ResourceTable {...baseProps} data={makeItems(5)} onRowClick={onRowClick} />
    );

    const rows = dataRows(container);
    fireEvent.click(rows[2]);

    expect(focusedRow(container)?.textContent).toContain("pod-2");

    // Arrow keys continue from the clicked row
    press(container, "ArrowDown");
    expect(focusedRow(container)?.textContent).toContain("pod-3");
  });

  it("keeps the focus on the same resource when rows reorder", () => {
    const items = makeItems(5);
    const { container, rerender } = render(
      <ResourceTable {...baseProps} data={items} />
    );

    press(container, "ArrowDown");
    press(container, "ArrowDown");
    expect(focusedRow(container)?.textContent).toContain("pod-1");

    // A watch update moves pod-1 to the front
    const reordered = [items[1], items[0], ...items.slice(2)];
    rerender(<ResourceTable {...baseProps} data={reordered} />);

    expect(focusedRow(container)?.textContent).toContain("pod-1");
    expect(focusedRow(container)?.getAttribute("data-index")).toBe("0");
  });

  it("keeps a position when the focused row is deleted", () => {
    const items = makeItems(5);
    const { container, rerender } = render(
      <ResourceTable {...baseProps} data={items} />
    );

    press(container, "ArrowDown");
    press(container, "ArrowDown");
    expect(focusedRow(container)?.textContent).toContain("pod-1");

    rerender(
      <ResourceTable {...baseProps} data={items.filter((i) => i.name !== "pod-1")} />
    );

    // Focus does not jump back to the top of the list
    expect(focusedRow(container)?.textContent).toContain("pod-2");
  });

  it("clears the focus when the table empties", () => {
    const { container, rerender } = render(
      <ResourceTable {...baseProps} data={makeItems(5)} />
    );

    press(container, "ArrowDown");
    expect(focusedRow(container)).not.toBeNull();

    rerender(<ResourceTable {...baseProps} data={[]} />);
    expect(focusedRow(container)).toBeNull();
    expect(grid(container).getAttribute("aria-activedescendant")).toBeNull();
  });
});

describe("ResourceTable user column widths", () => {
  it("clips no-truncate cells instead of letting them spill into the next column", () => {
    // Regression: a narrowed actions column let its buttons overflow into
    // the neighbouring cells.
    const cols: Column<Item>[] = [
      { key: "name", label: "Name" },
      { key: "status", label: "Status", noTruncate: true },
    ];
    const { container } = render(
      <ResourceTable
        {...baseProps}
        columns={cols}
        data={makeItems(1)}
        columnWidths={{ name: 200, status: 60 }}
      />,
    );
    const cells = dataRows(container)[0].querySelectorAll("td");
    expect(cells[0]).toHaveClass("truncate");
    expect(cells[1]).toHaveClass("overflow-hidden");
    expect(cells[1]).not.toHaveClass("truncate");
  });
});

describe("ResourceTable column resize", () => {
  it("ignores a click with a few px of jitter on the handle", () => {
    // Regression: 1px of movement saved every width and marked the layout
    // as customized.
    const onColumnWidthsChange = jest.fn();
    const { container } = render(
      <ResourceTable
        {...baseProps}
        data={makeItems(1)}
        onColumnWidthsChange={onColumnWidthsChange}
      />
    );
    const handle = container.querySelector<HTMLElement>(
      'th[data-column-key="name"] [role="separator"]'
    )!;
    const fire = (type: string, clientX: number) =>
      handle.dispatchEvent(new MouseEvent(type, { bubbles: true, clientX }));
    fire("pointerdown", 0);
    fire("pointermove", 1);
    fire("pointerup", 1);
    expect(onColumnWidthsChange).not.toHaveBeenCalled();
  });

  // jsdom has no pointer capture.
  beforeAll(() => {
    HTMLElement.prototype.setPointerCapture = jest.fn();
  });
  afterAll(() => {
    delete (HTMLElement.prototype as Partial<HTMLElement>).setPointerCapture;
  });

  it("keeps saved widths of hidden columns when another column is resized", () => {
    // Regression: the snapshot only covered rendered headers, so a resize
    // dropped the saved width of every hidden column.
    const onColumnWidthsChange = jest.fn();
    const { container } = render(
      <ResourceTable
        {...baseProps}
        data={makeItems(1)}
        columnWidths={{ name: 200, hiddenCol: 300 }}
        onColumnWidthsChange={onColumnWidthsChange}
      />,
    );
    const handle = container.querySelector<HTMLElement>(
      'th[data-column-key="name"] [role="separator"]',
    )!;
    const fire = (type: string, clientX: number) =>
      handle.dispatchEvent(new MouseEvent(type, { bubbles: true, clientX }));
    fire("pointerdown", 0);
    fire("pointermove", 40);
    fire("pointerup", 40);

    // Only the changed column is stored next to the existing hidden one;
    // "status" stays on its automatic width.
    expect(onColumnWidthsChange).toHaveBeenCalledWith({
      hiddenCol: 300,
      name: 840,
    });
  });

  it("drops a saved width once it is back at the automatic width", () => {
    // Regression: dragging a column back to where it started still left a
    // saved width, so the layout stayed marked as customized.
    // In jsdom every column measures to MIN_COLUMN_WIDTH (48px) automatically.
    const onColumnWidthsChange = jest.fn();
    const { container } = render(
      <ResourceTable
        {...baseProps}
        data={makeItems(1)}
        columnWidths={{ name: 200 }}
        onColumnWidthsChange={onColumnWidthsChange}
      />,
    );
    const handle = container.querySelector<HTMLElement>(
      'th[data-column-key="name"] [role="separator"]',
    )!;
    const fire = (type: string, clientX: number) =>
      handle.dispatchEvent(new MouseEvent(type, { bubbles: true, clientX }));
    // offsetWidth is mocked to 800; drag far left to hit the 48px floor
    fire("pointerdown", 800);
    fire("pointermove", 0);
    fire("pointerup", 0);
    expect(onColumnWidthsChange).toHaveBeenCalledWith({});
  });
});

describe("ResourceTable saved and automatic widths", () => {
  it("keeps unsaved columns on their automatic width next to saved ones", () => {
    // Regression: a column without a saved width (shown again, new in an
    // update) shared the leftover space with the filler column.
    const threeColumns: Column<Item>[] = [
      ...columns,
      { key: "extra", label: "Extra" },
    ];
    const { container } = render(
      <ResourceTable
        {...baseProps}
        columns={threeColumns}
        data={makeItems(1)}
        columnWidths={{ name: 200 }}
      />,
    );
    const th = (key: string) =>
      container.querySelector<HTMLElement>(`th[data-column-key="${key}"]`)!;
    expect(th("name").style.width).toBe("200px");
    expect(th("status").style.width).toBe("48px");
    // "extra" is the flexible column that takes the leftover
    expect(th("extra").style.width).toBe("");
  });
});

describe("columnDragCss", () => {
  it("never targets the virtualizer spacer rows", () => {
    // Regression: tr > :nth-child(1) matched the aria-hidden spacer cell,
    // putting will-change and a background on a huge invisible cell.
    for (const dragging of [true, false]) {
      const css = columnDragCss("s", 1, 10, undefined, dragging);
      const selectors = css
        .match(/[^{}]+(?=\{)/g)!
        .filter((sel) => sel.includes("tbody") || !sel.includes("thead"));
      selectors.forEach((sel) =>
        expect(sel).toContain("tr:not([aria-hidden])"),
      );
    }
  });
});

describe("ResourceTable automatic widths", () => {
  it("caps automatic widths so one long text can't take over the table", () => {
    // Regression: an event message measured several thousand px wide and
    // pushed every other column off screen.
    jest.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(5000);
    const { container } = render(<ResourceTable {...baseProps} data={makeItems(1)} />);
    const name = container.querySelector<HTMLElement>('th[data-column-key="name"]')!;
    expect(name.style.width).toBe("360px");
  });
});

describe("column measuring", () => {
  const buildTable = () => {
    const table = document.createElement("table");
    table.innerHTML =
      '<thead><tr><th></th></tr></thead>' +
      '<tbody><tr><td style="padding-right:8px"><span data-slot="badge">Warning</span></td></tr></tbody>';
    document.body.appendChild(table);
    return table;
  };

  it("counts the cell's end padding when fitting content", () => {
    // Regression: scrollWidth leaves out the end padding, so fitted badge
    // columns came out a few px short and showed an ellipsis.
    // The cell overflows (100 > 90); its children don't.
    jest
      .spyOn(HTMLElement.prototype, "scrollWidth", "get")
      .mockImplementation(function (this: HTMLElement) {
        return this.tagName === "TD" ? 100 : 0;
      });
    jest
      .spyOn(HTMLElement.prototype, "clientWidth", "get")
      .mockImplementation(function (this: HTMLElement) {
        return this.tagName === "TD" ? 90 : 0;
      });
    const table = buildTable();
    const th = table.querySelector("th")!;
    // 100 content + 8 td end padding + 2 slack
    expect(measureContentWidth(th, table, 1)).toBe(110);
    table.remove();
  });

  it("adds no end padding when the content fits", () => {
    // Fitting content's scrollWidth already includes the padding.
    jest.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(100);
    jest.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(100);
    const table = buildTable();
    const th = table.querySelector("th")!;
    expect(measureContentWidth(th, table, 1)).toBe(102);
    table.remove();
  });

  it("keeps a column at least as wide as its widest badge", () => {
    // Regression: narrowing a column cut badges in half.
    const table = buildTable();
    const td = table.querySelector("td")!;
    const badge = table.querySelector<HTMLElement>("[data-slot='badge']")!;
    td.getBoundingClientRect = () => ({ left: 100 }) as DOMRect;
    badge.getBoundingClientRect = () => ({ right: 190 }) as DOMRect;
    expect(measureBadgeWidth(table, 1)).toBe(98);
    table.remove();
  });

  it("does not treat a usage-bar track as a badge", () => {
    // Regression: the rounded-full bar in CPU/Memory cells spans the whole
    // cell, so those columns could never be narrowed.
    const table = buildTable();
    const td = table.querySelector("td")!;
    td.innerHTML = '<div class="h-1 rounded-full"></div>';
    td.getBoundingClientRect = () => ({ left: 100 }) as DOMRect;
    (td.firstElementChild as HTMLElement).getBoundingClientRect = () =>
      ({ right: 260 }) as DOMRect;
    expect(measureBadgeWidth(table, 1)).toBe(0);
    table.remove();
  });
});

describe("ResourceTable double-click auto-fit", () => {
  it("saves nothing when the column already fits its content", () => {
    // Regression: after a layout reset, a double-click that changed nothing
    // still stored every width and marked the layout as customized.
    // offsetWidth is 800 (beforeEach); content measures 798 + 2 slack.
    jest.spyOn(HTMLElement.prototype, "scrollWidth", "get").mockReturnValue(798);
    jest.spyOn(HTMLElement.prototype, "clientWidth", "get").mockReturnValue(798);
    const onColumnWidthsChange = jest.fn();
    const { container } = render(
      <ResourceTable
        {...baseProps}
        data={makeItems(1)}
        onColumnWidthsChange={onColumnWidthsChange}
      />
    );
    const handle = container.querySelector<HTMLElement>(
      'th[data-column-key="name"] [role="separator"]'
    )!;
    fireEvent.doubleClick(handle);
    expect(onColumnWidthsChange).not.toHaveBeenCalled();
  });
});

describe("ResourceTable double-click matches the default width", () => {
  it("does not go below the view's declared width, like the automatic width", () => {
    // Regression: auto widths use the declared width as a floor, the
    // double-click didn't, so it stored a narrower width and the layout
    // stayed marked as customized.
    // jsdom: content measures ~2px, the declared class measures 800px.
    const onColumnWidthsChange = jest.fn();
    const { container } = render(
      <ResourceTable
        {...baseProps}
        columns={[{ key: "name", label: "Name", width: "w-40" }, columns[1]]}
        data={makeItems(1)}
        onColumnWidthsChange={onColumnWidthsChange}
      />,
    );
    const handle = container.querySelector<HTMLElement>(
      'th[data-column-key="name"] [role="separator"]',
    )!;
    fireEvent.doubleClick(handle);
    expect(onColumnWidthsChange).not.toHaveBeenCalled();
  });
});

describe("ResourceTable pinned actions column", () => {
  it("pins opaque View Details and Logs icon buttons to the right edge", () => {
    const onViewDetails = jest.fn();
    const onViewLogs = jest.fn();
    const items = makeItems(2);
    const { container } = render(
      <ResourceTable
        {...baseProps}
        data={items}
        onViewDetails={onViewDetails}
        onViewLogs={onViewLogs}
      />
    );

    const headerCell = container.querySelector(
      'th[data-pinned-actions="true"]'
    );
    const bodyCells = container.querySelectorAll(
      'td[data-pinned-actions="true"]'
    );

    expect(headerCell).not.toBeNull();
    expect(headerCell?.className).toContain("sticky");
    expect(headerCell?.className).toContain("right-0");
    expect(headerCell?.className).toContain("pinned-actions-cell");
    expect(bodyCells).toHaveLength(2);
    bodyCells.forEach((cell) => {
      expect(cell.className).toContain("sticky");
      expect(cell.className).toContain("right-0");
      expect(cell.className).toContain("pinned-actions-cell");
    });

    const detailButtons = container.querySelectorAll(
      'button[aria-label="common.viewDetails"]'
    );
    const logButtons = container.querySelectorAll(
      'button[aria-label="logs.viewLogs"]'
    );
    expect(detailButtons).toHaveLength(2);
    expect(logButtons).toHaveLength(2);

    fireEvent.click(detailButtons[0]);
    expect(onViewDetails).toHaveBeenCalledWith(items[0]);

    fireEvent.click(logButtons[1]);
    expect(onViewLogs).toHaveBeenCalledWith(items[1]);
  });
});
