import { applyColumnPrefs, EMPTY_PREFS, isColumnLayoutCustomized, mergeColumnOrder, MIN_COLUMN_WIDTH, useTableColumnsStore } from "../table-columns-store";

const cols = ["name", "namespace", "status", "age"].map((key) => ({ key }));
const keys = (c: { key: string }[]) => c.map((x) => x.key);

describe("applyColumnPrefs", () => {
  it("returns defaults without prefs", () => {
    expect(keys(applyColumnPrefs(cols, EMPTY_PREFS))).toEqual(["name", "namespace", "status", "age"]);
  });

  it("applies saved order and hidden columns", () => {
    const prefs = { order: ["age", "name", "namespace", "status"], hidden: ["namespace"], widths: {} };
    expect(keys(applyColumnPrefs(cols, prefs))).toEqual(["age", "name", "status"]);
  });

  it("drops unknown saved keys", () => {
    const prefs = { order: ["gone", "status", "name"], hidden: ["gone"], widths: {} };
    expect(keys(applyColumnPrefs(cols, prefs))).toEqual(["status", "age", "name", "namespace"]);
  });

  it("inserts columns missing from the saved order after their default predecessor", () => {
    // "status" is new since the layout was saved
    const prefs = { order: ["age", "namespace", "name"], hidden: [], widths: {} };
    expect(keys(applyColumnPrefs(cols, prefs))).toEqual(["age", "namespace", "status", "name"]);
  });

  it("puts a new first column first", () => {
    const prefs = { order: ["age", "status", "namespace"], hidden: [], widths: {} };
    expect(keys(applyColumnPrefs(cols, prefs))).toEqual(["name", "age", "status", "namespace"]);
  });

  it("never hides every column", () => {
    const prefs = { order: [], hidden: ["name", "namespace", "status", "age"], widths: {} };
    expect(keys(applyColumnPrefs(cols, prefs))).toEqual(["name", "namespace", "status", "age"]);
  });
});

describe("useTableColumnsStore", () => {
  beforeEach(() => useTableColumnsStore.setState({ tables: {} }));

  it("keeps tables independent and resets one", () => {
    const s = useTableColumnsStore.getState();
    s.setHidden("pods", "age", true);
    s.setHidden("nodes", "age", true);
    s.reset("pods");
    const { tables } = useTableColumnsStore.getState();
    expect(tables.pods).toBeUndefined();
    expect(tables.nodes.hidden).toEqual(["age"]);
  });

  it("clamps and rounds widths and replaces the whole map", () => {
    const s = useTableColumnsStore.getState();
    s.setWidths("pods", { name: 10, age: 120.6 });
    expect(useTableColumnsStore.getState().tables.pods.widths).toEqual({ name: MIN_COLUMN_WIDTH, age: 121 });
    s.setWidths("pods", { age: 80 });
    expect(useTableColumnsStore.getState().tables.pods.widths).toEqual({ age: 80 });
  });
});

describe("isColumnLayoutCustomized", () => {
  const prefs = (p: Partial<typeof EMPTY_PREFS>) => ({ ...EMPTY_PREFS, ...p });

  it("is false for defaults, including a saved order equal to the default", () => {
    expect(isColumnLayoutCustomized(cols, EMPTY_PREFS)).toBe(false);
    expect(isColumnLayoutCustomized(cols, prefs({ order: ["name", "namespace", "status", "age"] }))).toBe(false);
  });

  it("is true for a changed order, a hidden column or a saved width", () => {
    expect(isColumnLayoutCustomized(cols, prefs({ order: ["age", "name"] }))).toBe(true);
    expect(isColumnLayoutCustomized(cols, prefs({ hidden: ["age"] }))).toBe(true);
    expect(isColumnLayoutCustomized(cols, prefs({ widths: { name: 200 } }))).toBe(true);
  });

  it("ignores prefs for columns the view doesn't have", () => {
    expect(isColumnLayoutCustomized(cols, prefs({ hidden: ["gone"], widths: { gone: 90 } }))).toBe(false);
  });
});

describe("mergeColumnOrder", () => {
  it("keeps saved keys of absent columns after their saved predecessor", () => {
    // Regression: a reorder saved only the present columns, so a column of
    // another CRD version lost its custom position.
    expect(mergeColumnOrder(["x", "name", "age"], ["age", "name"])).toEqual(["x", "age", "name"]);
    expect(mergeColumnOrder(["name", "x", "age"], ["age", "name"])).toEqual(["age", "name", "x"]);
  });

  it("is the current order when nothing is absent", () => {
    expect(mergeColumnOrder(["a", "b"], ["b", "a"])).toEqual(["b", "a"]);
  });
});
