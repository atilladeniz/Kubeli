import { applyColumnPrefs, EMPTY_PREFS, MIN_COLUMN_WIDTH, useTableColumnsStore } from "../table-columns-store";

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
