import { create } from "zustand";
import type { GraphNode, GraphEdge, GraphData } from "../types";
import { type KubeliError, toKubeliError } from "../types/errors";
import { generateResourceGraph } from "../tauri/commands";

// Extended node data for React Flow (includes position)
export interface DiagramNode extends GraphNode {
  position: { x: number; y: number };
  width?: number;
  height?: number;
}

export interface CachedNamespaceGraph {
  nodes: DiagramNode[];
  edges: GraphEdge[];
  error: KubeliError | null;
  fetchedAt: number;
}

export const MAX_NAMESPACE_CACHE = 10;

export interface TraceResult {
  tracedNodeIds: Set<string>;
  tracedEdgeIds: Set<string>;
}

/**
 * Pick the default namespace for the diagram when none is selected yet:
 * prefers `"default"` if available, otherwise the first available namespace.
 */
export function resolveDefaultDiagramNamespace(
  availableNamespaces: string[],
  fallbackNamespaces: string[] = []
): string | null {
  const candidates =
    availableNamespaces.length > 0 ? availableNamespaces : fallbackNamespaces;
  if (candidates.length === 0) return null;
  return candidates.includes("default") ? "default" : candidates[0];
}

export function namespaceCacheKey(namespaces: string[]): string | null {
  if (namespaces.length === 0) return null;
  return [...namespaces].sort().join(",");
}

/**
 * Merge a single-namespace `incoming` graph into the existing multi-namespace
 * diagram without re-fetching already loaded namespaces:
 * - Ensures every loaded namespace has a `Namespace` group node (`ns-{ns}`)
 * - Wraps top-level resources of each loaded namespace into `ns-{ns}`
 * - Replaces `external` placeholder nodes whose namespace is now loaded and
 *   rewires cross-namespace edges directly to the real Service (or Namespace)
 */
export function mergeNamespaceGraph(
  existingNodes: DiagramNode[],
  existingEdges: GraphEdge[],
  loadedNamespaces: string[],
  incomingNs: string,
  incoming: GraphData
): { nodes: DiagramNode[]; edges: GraphEdge[] } {
  const allNamespaces = Array.from(new Set([...loadedNamespaces, incomingNs]));
  const loadedSet = new Set(allNamespaces);

  const prevById = new Map(existingNodes.map((n) => [n.id, n]));
  const incomingNodeIds = new Set(incoming.nodes.map((n) => n.id));

  // Keep existing nodes from other namespaces, excluding:
  // - external placeholders belonging to any now-loaded namespace
  // - stale nodes belonging to incomingNs (we replace them with fresh incoming nodes)
  const keptExisting = existingNodes.filter((n) => {
    if (n.node_type === "external" && n.namespace && loadedSet.has(n.namespace)) {
      return false;
    }
    if (n.node_type === "namespace" && n.name === incomingNs) {
      return false;
    }
    if (n.namespace === incomingNs && n.node_type !== "external") {
      return false;
    }
    if (incomingNodeIds.has(n.id)) {
      return false;
    }
    return true;
  });

  // Ensure a Namespace group node exists for each loaded namespace when > 1 ns
  const useNsGroups = allNamespaces.length > 1;
  const nsGroupMap = new Map<string, DiagramNode>();
  if (useNsGroups) {
    for (const ns of allNamespaces) {
      const nsId = `ns-${ns}`;
      const existingNsNode = keptExisting.find((n) => n.id === nsId);
      if (existingNsNode) {
        nsGroupMap.set(ns, existingNsNode);
      } else {
        const prev = prevById.get(nsId);
        nsGroupMap.set(ns, {
          id: nsId,
          uid: nsId,
          name: ns,
          namespace: null,
          node_type: "namespace",
          status: "healthy",
          parent_id: null,
          ready_status: null,
          replicas: null,
          subtitle: null,
          is_group: true,
          child_count: 0,
          position: prev?.position ?? { x: 0, y: 0 },
          width: prev?.width,
          height: prev?.height,
        });
      }
    }
  }

  const normalizeNode = (raw: GraphNode | DiagramNode): DiagramNode => {
    const prev = prevById.get(raw.id);
    const position =
      "position" in raw && (raw.position.x !== 0 || raw.position.y !== 0)
        ? raw.position
        : prev?.position ?? { x: 0, y: 0 };
    const width = "width" in raw && raw.width ? raw.width : prev?.width;
    const height = "height" in raw && raw.height ? raw.height : prev?.height;

    // Attach top-level non-external nodes to their Namespace group when multi-ns
    let parentId = raw.parent_id;
    if (
      useNsGroups &&
      raw.node_type !== "namespace" &&
      raw.node_type !== "external" &&
      (!parentId || !prevById.has(parentId)) &&
      raw.namespace &&
      loadedSet.has(raw.namespace)
    ) {
      const candidateParent = `ns-${raw.namespace}`;
      if (!parentId) {
        parentId = candidateParent;
      }
    }

    return {
      ...raw,
      parent_id: parentId,
      position,
      width,
      height,
    };
  };

  // Combine non-namespace nodes from keptExisting + incoming (skip external placeholders for loaded namespaces)
  const combinedNonNs: DiagramNode[] = [];
  const seenIds = new Set<string>();

  for (const n of keptExisting) {
    if (n.node_type === "namespace") continue;
    if (seenIds.has(n.id)) continue;
    seenIds.add(n.id);
    combinedNonNs.push(normalizeNode(n));
  }

  for (const raw of incoming.nodes) {
    if (raw.node_type === "namespace") continue;
    if (raw.node_type === "external" && raw.namespace && loadedSet.has(raw.namespace)) {
      continue;
    }
    if (seenIds.has(raw.id)) continue;
    seenIds.add(raw.id);
    combinedNonNs.push(normalizeNode(raw));
  }

  // Update child_count for Namespace groups and prepend Namespace nodes
  const finalNodes: DiagramNode[] = [];
  if (useNsGroups) {
    for (const [ns, nsNode] of nsGroupMap.entries()) {
      const nsId = `ns-${ns}`;
      const directChildren = combinedNonNs.filter((n) => n.parent_id === nsId).length;
      finalNodes.push({ ...nsNode, child_count: directChildren });
    }
  }
  finalNodes.push(...combinedNonNs);

  const finalNodeIdSet = new Set(finalNodes.map((n) => n.id));
  const externalLookup = new Map<string, { namespace: string; name: string }>();
  for (const n of existingNodes) {
    if (n.node_type === "external" && n.namespace) {
      externalLookup.set(n.id, { namespace: n.namespace, name: n.name });
    }
  }
  for (const n of incoming.nodes) {
    if (n.node_type === "external" && n.namespace) {
      externalLookup.set(n.id, { namespace: n.namespace, name: n.name });
    }
  }

  // Rewire external placeholder IDs to real Service/Namespace IDs when loaded
  const resolveEndpoint = (id: string): string => {
    if (finalNodeIdSet.has(id)) return id;
    const ext = externalLookup.get(id);
    if (!ext || !loadedSet.has(ext.namespace)) return id;

    if (!id.startsWith("ext-ns-")) {
      const realSvcId = `svc-${ext.namespace}-${ext.name}`;
      if (finalNodeIdSet.has(realSvcId)) return realSvcId;
    }
    const nsId = `ns-${ext.namespace}`;
    if (finalNodeIdSet.has(nsId)) return nsId;
    return id;
  };

  const mergedEdges: GraphEdge[] = [];
  const seenEdgeIds = new Set<string>();
  for (const edge of [...existingEdges, ...incoming.edges]) {
    const source = resolveEndpoint(edge.source);
    const target = resolveEndpoint(edge.target);
    if (!finalNodeIdSet.has(source) || !finalNodeIdSet.has(target)) continue;
    const edgeId =
      source === edge.source && target === edge.target
        ? edge.id
        : `edge-${source}-to-${target}`;
    if (seenEdgeIds.has(edgeId)) continue;
    seenEdgeIds.add(edgeId);
    mergedEdges.push({
      ...edge,
      id: edgeId,
      source,
      target,
    });
  }

  return { nodes: finalNodes, edges: mergedEdges };
}

/**
 * Compute all upstream and downstream nodes/edges reachable from `selectedNodeId`.
 * Walks upstream (`incoming`) and downstream (`outgoing`) separately so sibling
 * pods behind a shared Service do not leak into a single pod's trace.
 */
export function computeTraceGraph(
  selectedNodeId: string | null,
  nodes: Pick<GraphNode, "id" | "parent_id">[],
  edges: Pick<GraphEdge, "id" | "source" | "target">[]
): TraceResult {
  const tracedNodeIds = new Set<string>();
  const tracedEdgeIds = new Set<string>();

  if (!selectedNodeId) {
    return { tracedNodeIds, tracedEdgeIds };
  }

  const nodeById = new Map(nodes.map((n) => [n.id, n]));
  if (!nodeById.has(selectedNodeId)) {
    return { tracedNodeIds, tracedEdgeIds };
  }

  const outgoing = new Map<string, Array<{ id: string; target: string }>>();
  const incoming = new Map<string, Array<{ id: string; source: string }>>();
  for (const edge of edges) {
    const outList = outgoing.get(edge.source) ?? [];
    outList.push({ id: edge.id, target: edge.target });
    outgoing.set(edge.source, outList);

    const inList = incoming.get(edge.target) ?? [];
    inList.push({ id: edge.id, source: edge.source });
    incoming.set(edge.target, inList);
  }

  // Seed nodes: the selected node plus any direct children (e.g., Pods inside a Deployment)
  const seeds = [selectedNodeId];
  tracedNodeIds.add(selectedNodeId);
  for (const n of nodes) {
    if (n.parent_id === selectedNodeId) {
      seeds.push(n.id);
      tracedNodeIds.add(n.id);
    }
  }

  // Upstream BFS
  const upQueue = [...seeds];
  const visitedUp = new Set<string>(seeds);
  while (upQueue.length > 0) {
    const current = upQueue.shift()!;
    for (const edge of incoming.get(current) ?? []) {
      tracedEdgeIds.add(edge.id);
      tracedNodeIds.add(edge.source);
      if (!visitedUp.has(edge.source)) {
        visitedUp.add(edge.source);
        upQueue.push(edge.source);
      }
    }
  }

  // Downstream BFS
  const downQueue = [...seeds];
  const visitedDown = new Set<string>(seeds);
  while (downQueue.length > 0) {
    const current = downQueue.shift()!;
    for (const edge of outgoing.get(current) ?? []) {
      tracedEdgeIds.add(edge.id);
      tracedNodeIds.add(edge.target);
      if (!visitedDown.has(edge.target)) {
        visitedDown.add(edge.target);
        downQueue.push(edge.target);
      }
    }
  }

  // Keep parent container groups (e.g., Namespace / Deployment) visible for traced nodes
  for (const id of [...tracedNodeIds]) {
    let curr = nodeById.get(id);
    while (curr?.parent_id) {
      tracedNodeIds.add(curr.parent_id);
      curr = nodeById.get(curr.parent_id);
    }
  }

  return { tracedNodeIds, tracedEdgeIds };
}

function writeNamespaceCache(
  cache: Record<string, CachedNamespaceGraph>,
  key: string,
  entry: CachedNamespaceGraph
): Record<string, CachedNamespaceGraph> {
  const next = { ...cache };
  delete next[key];
  next[key] = entry;
  const keys = Object.keys(next);
  for (let i = 0; i < keys.length - MAX_NAMESPACE_CACHE; i++) {
    delete next[keys[i]];
  }
  return next;
}

function buildPartialRbacError(errors: string[]): KubeliError | null {
  if (errors.length === 0) return null;
  return {
    kind: "Forbidden",
    message: "Some resources could not be loaded due to access restrictions",
    suggestions: [
      "Check RBAC role assignments for your user",
      "Configure accessible namespaces in the sidebar",
    ],
    retryable: true,
    detail: errors.join("\n"),
  };
}

interface DiagramState {
  // Graph data
  nodes: DiagramNode[];
  edges: GraphEdge[];
  namespaceCache: Record<string, CachedNamespaceGraph>;
  /** Cluster context the graph and cache belong to. */
  graphContext: string | null;
  /** Bumped whenever the graph is cleared; in-flight fetches from an older
   *  generation (e.g. the previous cluster) are dropped when they resolve. */
  graphGeneration: number;

  // UI state (in-memory only: persists across page navigation until app restart)
  selectedNamespaces: string[];
  isLoading: boolean;
  error: KubeliError | null;
  selectedNodeId: string | null;
  searchQuery: string;
  highlightedNodeIds: Set<string>;

  // Filters
  visibleNodeTypes: Set<string>;

  // Actions
  fetchGraph: (namespaces?: string[]) => Promise<void>;
  expandNamespace: (namespace: string) => Promise<void>;
  setSelectedNamespaces: (namespaces: string[]) => void;
  addNamespace: (namespace: string) => void;
  removeNamespace: (namespace: string) => void;
  setNodePositionsAndSizes: (
    positions: Map<string, { x: number; y: number }>,
    sizes: Map<string, { width: number; height: number }>
  ) => void;
  setSelectedNode: (nodeId: string | null) => void;
  setSearchQuery: (query: string) => void;
  toggleNodeTypeFilter: (nodeType: string) => void;
  resetFilters: () => void;
  clearGraph: () => void;
  /** Tie the graph to a cluster context; clears it when the context changes.
   *  Returns true if it was cleared. */
  bindContext: (context: string | null) => boolean;
}

// Namespace expands still in flight. Only the last one to finish writes the
// combined cache entry and ends the loading state, so an expand that returns
// early can't cache or show a graph that is missing a namespace still loading.
let pendingExpands = 0;

const ALL_NODE_TYPES = new Set([
  "namespace",
  "ingress",
  "service",
  "deployment",
  "pod",
  "external",
]);

export const useDiagramStore = create<DiagramState>((set, get) => ({
  nodes: [],
  edges: [],
  namespaceCache: {},
  graphContext: null,
  graphGeneration: 0,
  selectedNamespaces: [],
  isLoading: false,
  error: null,
  selectedNodeId: null,
  searchQuery: "",
  highlightedNodeIds: new Set(),
  visibleNodeTypes: new Set(ALL_NODE_TYPES),

  fetchGraph: async (namespaces?: string[]) => {
    const targetNamespaces = namespaces ?? get().selectedNamespaces;
    const cacheKey = namespaceCacheKey(targetNamespaces);
    const generation = get().graphGeneration;

    set({ isLoading: true, error: null });
    try {
      const data: GraphData = await generateResourceGraph(targetNamespaces);
      if (get().graphGeneration !== generation) return;

      const prevNodes =
        cacheKey && get().namespaceCache[cacheKey]
          ? get().namespaceCache[cacheKey].nodes
          : get().nodes;
      const prevById = new Map(prevNodes.map((n) => [n.id, n]));
      const diagramNodes: DiagramNode[] = data.nodes.map((node) => {
        const prev = prevById.get(node.id);
        return {
          ...node,
          position: prev?.position ?? { x: 0, y: 0 },
          width: prev?.width,
          height: prev?.height,
        };
      });

      const error = buildPartialRbacError(data.errors);

      set((state) => {
        const nextCache = cacheKey
          ? writeNamespaceCache(state.namespaceCache, cacheKey, {
              nodes: diagramNodes,
              edges: data.edges,
              error,
              fetchedAt: Date.now(),
            })
          : state.namespaceCache;

        const currentKey = namespaceCacheKey(state.selectedNamespaces);
        const isCurrentTarget =
          cacheKey === null ||
          currentKey === cacheKey ||
          state.selectedNamespaces.length === 0;

        if (!isCurrentTarget) {
          return { namespaceCache: nextCache };
        }

        const nextSelected =
          state.selectedNodeId && diagramNodes.some((n) => n.id === state.selectedNodeId)
            ? state.selectedNodeId
            : null;

        return {
          nodes: diagramNodes,
          edges: data.edges,
          namespaceCache: nextCache,
          selectedNodeId: nextSelected,
          isLoading: false,
          error,
        };
      });
    } catch (e) {
      if (get().graphGeneration !== generation) return;
      set((state) => {
        const currentKey = namespaceCacheKey(state.selectedNamespaces);
        const isCurrentTarget =
          cacheKey === null ||
          currentKey === cacheKey ||
          state.selectedNamespaces.length === 0;
        if (!isCurrentTarget) return state;
        return {
          error: toKubeliError(e),
          isLoading: false,
        };
      });
    }
  },

  /**
   * Fetch ONLY the target namespace's graph and merge/connect it onto the
   * currently displayed diagram without clearing existing nodes.
   */
  expandNamespace: async (namespace: string) => {
    const current = get().selectedNamespaces;
    if (!namespace || current.includes(namespace)) return;

    const nextNamespaces = [...current, namespace];
    const combinedKey = namespaceCacheKey(nextNamespaces);
    const cachedCombined = combinedKey ? get().namespaceCache[combinedKey] : undefined;

    const generation = get().graphGeneration;

    // A cached combined graph shows instantly; the namespace is still
    // refreshed below so the cache never stands in for live data.
    set({
      selectedNamespaces: nextNamespaces,
      selectedNodeId: null,
      isLoading: true,
      error: null,
      ...(cachedCombined && {
        nodes: cachedCombined.nodes,
        edges: cachedCombined.edges,
      }),
    });

    // If single-ns cache exists for `namespace`, merge it immediately so the user
    // sees the connected graph right away, then still refresh `namespace` in background.
    const cachedSingle = get().namespaceCache[namespace];
    if (cachedSingle && !cachedCombined) {
      set((state) => {
        const merged = mergeNamespaceGraph(
          state.nodes,
          state.edges,
          current,
          namespace,
          { nodes: cachedSingle.nodes, edges: cachedSingle.edges, errors: [] }
        );
        return {
          nodes: merged.nodes,
          edges: merged.edges,
        };
      });
    }

    pendingExpands += 1;
    try {
      const incoming = await generateResourceGraph([namespace]);
      if (get().graphGeneration !== generation) return;
      const incomingErr = buildPartialRbacError(incoming.errors);
      const lastPending = pendingExpands === 1;

      set((state) => {
        // Guard: if user switched away or removed this namespace while loading, only cache single ns
        const singleDiagramNodes: DiagramNode[] = incoming.nodes.map((n) => ({
          ...n,
          position: { x: 0, y: 0 },
        }));
        let nextCache = writeNamespaceCache(state.namespaceCache, namespace, {
          nodes: singleDiagramNodes,
          edges: incoming.edges,
          error: incomingErr,
          fetchedAt: Date.now(),
        });

        if (!state.selectedNamespaces.includes(namespace)) {
          return { namespaceCache: nextCache };
        }

        const merged = mergeNamespaceGraph(
          state.nodes,
          state.edges,
          state.selectedNamespaces,
          namespace,
          incoming
        );
        const key = namespaceCacheKey(state.selectedNamespaces);
        if (key && lastPending) {
          nextCache = writeNamespaceCache(nextCache, key, {
            nodes: merged.nodes,
            edges: merged.edges,
            error: incomingErr,
            fetchedAt: Date.now(),
          });
        }

        return {
          nodes: merged.nodes,
          edges: merged.edges,
          namespaceCache: nextCache,
          isLoading: !lastPending,
          error: incomingErr,
        };
      });
    } catch (e) {
      if (get().graphGeneration !== generation) return;
      // Keep existing graph intact if fetching the new namespace fails
      set({
        error: toKubeliError(e),
        isLoading: pendingExpands > 1,
      });
    } finally {
      pendingExpands -= 1;
    }
  },

  setSelectedNamespaces: (namespaces: string[]) => {
    const unique = Array.from(new Set(namespaces));
    if (unique.length === 0) {
      set({
        selectedNamespaces: [],
        selectedNodeId: null,
        nodes: [],
        edges: [],
        error: null,
      });
      return;
    }

    const key = namespaceCacheKey(unique);
    const cached = key ? get().namespaceCache[key] : undefined;
    if (cached) {
      set({
        selectedNamespaces: unique,
        selectedNodeId: null,
        nodes: cached.nodes,
        edges: cached.edges,
        error: cached.error,
      });
    } else {
      set({
        selectedNamespaces: unique,
        selectedNodeId: null,
        nodes: [],
        edges: [],
        error: null,
      });
    }
  },

  addNamespace: (namespace: string) => {
    const current = get().selectedNamespaces;
    if (current.includes(namespace)) return;
    get().setSelectedNamespaces([...current, namespace]);
  },

  removeNamespace: (namespace: string) => {
    const current = get().selectedNamespaces;
    if (current.length <= 1 || !current.includes(namespace)) return;
    get().setSelectedNamespaces(current.filter((ns) => ns !== namespace));
  },

  setNodePositionsAndSizes: (
    positions: Map<string, { x: number; y: number }>,
    sizes: Map<string, { width: number; height: number }>
  ) => {
    set((state) => {
      const updatedNodes = state.nodes.map((node) => {
        const pos = positions.get(node.id);
        const size = sizes.get(node.id);

        return {
          ...node,
          position: pos || node.position,
          width: size?.width || node.width,
          height: size?.height || node.height,
        };
      });

      const key = namespaceCacheKey(state.selectedNamespaces);
      const existingCache = key ? state.namespaceCache[key] : undefined;
      const nextCache =
        key && existingCache
          ? writeNamespaceCache(state.namespaceCache, key, {
              ...existingCache,
              nodes: updatedNodes,
            })
          : state.namespaceCache;

      return {
        nodes: updatedNodes,
        namespaceCache: nextCache,
      };
    });
  },

  setSelectedNode: (nodeId: string | null) => {
    set({ selectedNodeId: nodeId });
  },

  setSearchQuery: (query: string) => {
    const { nodes } = get();
    const lowerQuery = query.toLowerCase();

    if (!query) {
      set({ searchQuery: "", highlightedNodeIds: new Set() });
      return;
    }

    const matchingIds = new Set(
      nodes
        .filter((node) => node.name.toLowerCase().includes(lowerQuery))
        .map((node) => node.id)
    );

    set({ searchQuery: query, highlightedNodeIds: matchingIds });
  },

  toggleNodeTypeFilter: (nodeType: string) => {
    const { visibleNodeTypes } = get();
    const newTypes = new Set(visibleNodeTypes);

    if (newTypes.has(nodeType)) {
      newTypes.delete(nodeType);
    } else {
      newTypes.add(nodeType);
    }

    set({ visibleNodeTypes: newTypes });
  },

  resetFilters: () => {
    set({
      visibleNodeTypes: new Set(ALL_NODE_TYPES),
      searchQuery: "",
      highlightedNodeIds: new Set(),
    });
  },

  clearGraph: () => {
    set((state) => ({
      graphGeneration: state.graphGeneration + 1,
      nodes: [],
      edges: [],
      namespaceCache: {},
      selectedNamespaces: [],
      error: null,
      selectedNodeId: null,
      searchQuery: "",
      highlightedNodeIds: new Set(),
      isLoading: false,
    }));
  },

  bindContext: (context) => {
    if (get().graphContext === context) return false;
    get().clearGraph();
    set({ graphContext: context });
    return true;
  },
}));
