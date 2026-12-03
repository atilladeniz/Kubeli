import { fireEvent, render, screen } from "@testing-library/react";
import { ResourceList } from "../ResourceList";
import { getVisiblePages } from "../components/ResourceListPagination";
import type { Column } from "../types";
import { useTableColumnsStore } from "@/lib/stores/table-columns-store";

jest.mock("next-intl", () => ({
  useTranslations: () => (key: string) => key,
}));

let mockSearchQuery = "";
jest.mock("@/lib/stores/tabs-store", () => ({
  useTabsStore: (selector: (s: Record<string, unknown>) => unknown) =>
    selector({
      activeTabId: "tab-1",
      tabs: [{ id: "tab-1", type: "pods", title: "Pods" }],
      searchQueries: { "tab-1": mockSearchQuery },
      activeFilters: {},
      setTabSearch: jest.fn(),
      setTabFilter: jest.fn(),
    }),
}));

jest.mock("../components/ResourceListHeader", () => ({
  ResourceListHeader: () => null,
}));

jest.mock("../components/ResourceTable", () => {
  // eslint-disable-next-line @typescript-eslint/no-require-imports
  const React = require("react");
  return {
    ResourceTable: ({
      data,
      columns,
      getRowKey,
    }: {
      data: unknown[];
      columns: { key: string }[];
      getRowKey: (item: unknown) => string;
    }) =>
      React.createElement(
        "div",
        { "data-testid": "table", "data-columns": columns.map((c) => c.key).join(",") },
        data.map((item) =>
          React.createElement(
            "div",
            { key: getRowKey(item), "data-testid": "row" },
            getRowKey(item)
          )
        )
      ),
  };
});

interface TestItem {
  uid: string;
  name: string;
  labels: Record<string, string>;
}

const items: TestItem[] = [
  { uid: "uid-a", name: "pod-a", labels: { app: "web" } },
  { uid: "uid-b", name: "pod-b", labels: { app: "api" } },
];

const columnsWithAccessor: Column<TestItem>[] = [
  { key: "name", label: "NAME" },
  {
    key: "labels",
    label: "LABELS",
    getSearchText: (item) =>
      Object.entries(item.labels)
        .map(([k, v]) => `${k}=${v}`)
        .join(", "),
  },
];

const columnsWithoutAccessor: Column<TestItem>[] = [
  { key: "name", label: "NAME" },
  { key: "labels", label: "LABELS" },
];

function renderList(columns: Column<TestItem>[]) {
  return render(
    <ResourceList
      title="Pods"
      data={items}
      columns={columns}
      isLoading={false}
      error={null}
      onRefresh={jest.fn()}
      getRowKey={(item) => item.uid}
    />
  );
}

describe("ResourceList search", () => {
  afterEach(() => {
    mockSearchQuery = "";
  });

  it("matches object cell content via getSearchText", () => {
    // Regression: object values stringify to "[object Object]", so label
    // content was unsearchable without a column-level accessor.
    mockSearchQuery = "app=web";
    renderList(columnsWithAccessor);

    const rows = screen.getAllByTestId("row");
    expect(rows).toHaveLength(1);
    expect(rows[0]).toHaveTextContent("uid-a");
  });

  it("falls back to matching primitive item fields", () => {
    mockSearchQuery = "pod-b";
    renderList(columnsWithAccessor);

    const rows = screen.getAllByTestId("row");
    expect(rows).toHaveLength(1);
    expect(rows[0]).toHaveTextContent("uid-b");
  });

  it("does not match object content without getSearchText", () => {
    mockSearchQuery = "app=web";
    renderList(columnsWithoutAccessor);

    expect(screen.queryAllByTestId("row")).toHaveLength(0);
  });

  it("shows all rows when the query is empty", () => {
    renderList(columnsWithAccessor);

    expect(screen.getAllByTestId("row")).toHaveLength(2);
  });
});

interface MetricItem {
  uid: string;
  name: string;
  readings: (number | null)[];
}

const metricItems: MetricItem[] = [
  { uid: "low", name: "low", readings: [9] },
  { uid: "none", name: "none", readings: [] },
  { uid: "high", name: "high", readings: [45, 92] },
];

// A computed column: "peak" names no field on the item
const metricColumns: Column<MetricItem>[] = [
  { key: "name", label: "NAME" },
  {
    key: "peak",
    label: "PEAK",
    sortable: true,
    sortValue: (item) => {
      const values = item.readings.filter((v): v is number => v !== null);
      return values.length > 0 ? Math.max(...values) : null;
    },
  },
];

function renderSorted(direction: "asc" | "desc") {
  return render(
    <ResourceList
      title="Metrics"
      data={metricItems}
      columns={metricColumns}
      isLoading={false}
      error={null}
      onRefresh={jest.fn()}
      getRowKey={(item) => item.uid}
      sortKey="peak"
      sortDirection={direction}
      onSortChange={jest.fn()}
    />
  );
}

describe("ResourceList sorting by computed columns", () => {
  const rowOrder = () => screen.getAllByTestId("row").map((r) => r.textContent);

  // Without sortValue the sort reads item["peak"], which is undefined for
  // every row, so the order never changes.
  it("sorts ascending by the column's sortValue", () => {
    renderSorted("asc");
    expect(rowOrder()).toEqual(["low", "high", "none"]);
  });

  it("sorts descending by the column's sortValue", () => {
    renderSorted("desc");
    expect(rowOrder()).toEqual(["high", "low", "none"]);
  });

  // An item without a reading is not "least utilized" — it has no value at all,
  // so it belongs at the bottom either way. Regression: returning the null
  // comparison direction-adjusted made it flip to the top on desc.
  it.each(["asc", "desc"] as const)("keeps null values last when %s", (direction) => {
    renderSorted(direction);
    expect(rowOrder().slice(-1)[0]).toBe("none");
  });
});

describe("ResourceList column layout", () => {
  afterEach(() => {
    mockSearchQuery = "";
    useTableColumnsStore.setState({ tables: {} });
  });

  it("passes only visible columns in the saved order to the table", () => {
    useTableColumnsStore.setState({
      tables: { pods: { order: ["labels", "name"], hidden: [], widths: {} } },
    });
    renderList(columnsWithAccessor);
    expect(screen.getByTestId("table")).toHaveAttribute("data-columns", "labels,name");
  });

  it("still searches a hidden column", () => {
    useTableColumnsStore.setState({
      tables: { pods: { order: [], hidden: ["labels"], widths: {} } },
    });
    mockSearchQuery = "app=web";
    renderList(columnsWithAccessor);

    expect(screen.getByTestId("table")).toHaveAttribute("data-columns", "name");
    const rows = screen.getAllByTestId("row");
    expect(rows).toHaveLength(1);
    expect(rows[0]).toHaveTextContent("uid-a");
  });
});

describe("ResourceList hiding the sort column", () => {
  afterEach(() => useTableColumnsStore.setState({ tables: {} }));

  const renderSorted = () =>
    render(
      <ResourceList
        title="Pods"
        data={items}
        columns={columnsWithAccessor}
        isLoading={false}
        error={null}
        onRefresh={jest.fn()}
        getRowKey={(item) => item.uid}
        sortKey="name"
        sortDirection="desc"
        onSortChange={jest.fn()}
      />
    );
  const rowOrder = () => screen.getAllByTestId("row").map((r) => r.textContent);

  it("sorts by the column while it is visible", () => {
    renderSorted();
    expect(rowOrder()).toEqual(["uid-b", "uid-a"]);
  });

  it("ignores a sort on a hidden column, even one the view restores on mount", () => {
    // Regression: views reset their default sort on remount, so rows were
    // ordered by a hidden column with no chevron anywhere.
    useTableColumnsStore.setState({
      tables: { pods: { order: [], hidden: ["name"], widths: {} } },
    });
    renderSorted();
    expect(rowOrder()).toEqual(["uid-a", "uid-b"]);
  });
});

describe("ResourceList pagination", () => {
  afterEach(() => {
    mockSearchQuery = "";
    useTableColumnsStore.setState({ tables: {} });
  });

  const manyItems: TestItem[] = Array.from({ length: 120 }, (_, i) => ({
    uid: `uid-${i + 1}`,
    name: `pod-${i + 1}`,
    labels: {},
  }));

  it("paginates 50 items per page by default and navigates between pages", () => {
    render(
      <ResourceList
        title="Pods"
        data={manyItems}
        columns={columnsWithAccessor}
        isLoading={false}
        error={null}
        onRefresh={jest.fn()}
        getRowKey={(item) => item.uid}
      />
    );

    const rowsPage1 = screen.getAllByTestId("row");
    expect(rowsPage1).toHaveLength(50);
    expect(rowsPage1[0]).toHaveTextContent("uid-1");
    expect(rowsPage1[49]).toHaveTextContent("uid-50");

    fireEvent.click(screen.getByRole("button", { name: "resourceList.nextPage" }));
    const rowsPage2 = screen.getAllByTestId("row");
    expect(rowsPage2).toHaveLength(50);
    expect(rowsPage2[0]).toHaveTextContent("uid-51");

    fireEvent.click(screen.getByRole("button", { name: "resourceList.lastPage" }));
    const rowsPage3 = screen.getAllByTestId("row");
    expect(rowsPage3).toHaveLength(20);
    expect(rowsPage3[0]).toHaveTextContent("uid-101");
    expect(rowsPage3[19]).toHaveTextContent("uid-120");
  });

  it("shows all rows when pageSize is set to 0 (All)", () => {
    useTableColumnsStore.setState({
      tables: { pods: { order: [], hidden: [], widths: {}, pageSize: 0 } },
    });

    render(
      <ResourceList
        title="Pods"
        data={manyItems}
        columns={columnsWithAccessor}
        isLoading={false}
        error={null}
        onRefresh={jest.fn()}
        getRowKey={(item) => item.uid}
      />
    );

    expect(screen.getAllByTestId("row")).toHaveLength(120);
  });

  it("resets to page 1 when search query changes", () => {
    const { rerender } = render(
      <ResourceList
        title="Pods"
        data={manyItems}
        columns={columnsWithAccessor}
        isLoading={false}
        error={null}
        onRefresh={jest.fn()}
        getRowKey={(item) => item.uid}
      />
    );

    fireEvent.click(screen.getByRole("button", { name: "resourceList.nextPage" }));
    expect(screen.getAllByTestId("row")[0]).toHaveTextContent("uid-51");

    mockSearchQuery = "pod-1";
    rerender(
      <ResourceList
        title="Pods"
        data={manyItems}
        columns={columnsWithAccessor}
        isLoading={false}
        error={null}
        onRefresh={jest.fn()}
        getRowKey={(item) => item.uid}
      />
    );

    expect(screen.getAllByTestId("row")[0]).toHaveTextContent("uid-1");
  });

  it("builds compact ellipsis page numbers for large page counts", () => {
    expect(getVisiblePages(1, 5)).toEqual([1, 2, 3, 4, 5]);
    expect(getVisiblePages(6, 12)).toEqual([1, "ellipsis", 5, 6, 7, "ellipsis", 12]);
  });
});
