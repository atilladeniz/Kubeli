import { create } from "zustand";
import { persist } from "zustand/middleware";

/** Per-table column layout chosen by the user. Keys are column keys. */
export interface ColumnPrefs {
  order: string[];
  hidden: string[];
  widths: Record<string, number>;
}

export const EMPTY_PREFS: ColumnPrefs = { order: [], hidden: [], widths: {} };
export const MIN_COLUMN_WIDTH = 48;

interface TableColumnsState {
  tables: Record<string, ColumnPrefs>;
  setOrder: (tableId: string, order: string[]) => void;
  setHidden: (tableId: string, key: string, hidden: boolean) => void;
  /** Replace the table's widths; a resize freezes every column, not just one. */
  setWidths: (tableId: string, widths: Record<string, number>) => void;
  reset: (tableId: string) => void;
}

/**
 * Merge saved prefs onto the view's default columns. Saved keys that no
 * longer exist are dropped; columns the saved order doesn't know (new in an
 * app update, or dynamic CRD columns) go right after their default
 * predecessor. If everything would be hidden, everything is shown.
 */
export function applyColumnPrefs<C extends { key: unknown }>(
  columns: C[],
  prefs: ColumnPrefs
): C[] {
  const byKey = new Map(columns.map((c) => [String(c.key), c]));
  const ordered = prefs.order.filter((k) => byKey.has(k));
  columns.forEach((c, i) => {
    const key = String(c.key);
    if (ordered.includes(key)) return;
    const prev = i > 0 ? ordered.indexOf(String(columns[i - 1].key)) : -1;
    ordered.splice(prev + 1, 0, key);
  });
  const visible = ordered.filter((k) => !prefs.hidden.includes(k));
  return (visible.length > 0 ? visible : ordered).map((k) => byKey.get(k)!);
}

/** True when the saved prefs change anything about the view's defaults. */
export function isColumnLayoutCustomized<C extends { key: unknown }>(
  columns: C[],
  prefs: ColumnPrefs
): boolean {
  const keys = new Set(columns.map((c) => String(c.key)));
  if (prefs.hidden.some((k) => keys.has(k))) return true;
  if (Object.keys(prefs.widths).some((k) => keys.has(k))) return true;
  const ordered = applyColumnPrefs(columns, { ...prefs, hidden: [] });
  return ordered.some((c, i) => c !== columns[i]);
}

const update = (
  state: TableColumnsState,
  tableId: string,
  fn: (p: ColumnPrefs) => Partial<ColumnPrefs>
) => {
  const current = state.tables[tableId] ?? EMPTY_PREFS;
  return { tables: { ...state.tables, [tableId]: { ...current, ...fn(current) } } };
};

export const useTableColumnsStore = create<TableColumnsState>()(
  persist(
    (set) => ({
      tables: {},
      setOrder: (tableId, order) => set((s) => update(s, tableId, () => ({ order }))),
      setHidden: (tableId, key, hidden) =>
        set((s) =>
          update(s, tableId, (p) => ({
            hidden: hidden
              ? [...p.hidden.filter((k) => k !== key), key]
              : p.hidden.filter((k) => k !== key),
          }))
        ),
      setWidths: (tableId, widths) =>
        set((s) =>
          update(s, tableId, () => ({
            widths: Object.fromEntries(
              Object.entries(widths).map(([k, w]) => [
                k,
                Math.max(MIN_COLUMN_WIDTH, Math.round(w)),
              ])
            ),
          }))
        ),
      reset: (tableId) =>
        set((s) => {
          const tables = { ...s.tables };
          delete tables[tableId];
          return { tables };
        }),
    }),
    { name: "kubeli-table-columns", version: 1 }
  )
);
