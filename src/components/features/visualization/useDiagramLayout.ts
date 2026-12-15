import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { MarkerType, type Edge, type Node } from "@xyflow/react";
import {
  computeTraceGraph,
  namespaceCacheKey,
  resolveDefaultDiagramNamespace,
  useDiagramStore,
} from "@/lib/stores/diagram-store";
import { useLayout } from "@/lib/hooks/useLayout";
import { preloadLayoutWorker } from "@/lib/workers/layout-worker";
import { useClusterStore } from "@/lib/stores/cluster-store";
import type { GraphEdge } from "@/lib/types";
import type { ResourceNodeData } from "./nodes/ResourceNode";
import type { GroupNodeData } from "./nodes/GroupNode";

type FlowNodeData = Record<string, unknown> & (ResourceNodeData | GroupNodeData);
type FlowNode = Node<FlowNodeData>;

const DEFAULT_EXTENT: [[number, number], [number, number]] = [
  [-1500, -1000],
  [2000, 2000],
];

type StoreNodes = ReturnType<typeof useDiagramStore.getState>["nodes"];

function hasCompleteLayout(nodes: StoreNodes): boolean {
  if (nodes.length === 0) return false;
  return nodes.every((n) => {
    if (n.is_group) {
      return n.width !== undefined && n.height !== undefined;
    }
    return n.position.x !== 0 || n.position.y !== 0;
  });
}

/**
 * Layout is a function of the graph topology (who exists, who is nested in
 * whom, and how edges connect them), not of node status. Status-only refreshes
 * must not trigger an ELK pass.
 */
function topologySignature(storeNodes: StoreNodes, storeEdges: GraphEdge[]): string {
  const nodePart = storeNodes
    .map((n) => `${n.id}:${n.parent_id ?? ""}:${n.node_type}:${n.is_group}`)
    .sort()
    .join("|");
  const edgePart = storeEdges
    .map((e) => `${e.id}:${e.source}:${e.target}`)
    .sort()
    .join("|");
  return `${nodePart}::${edgePart}`;
}

/**
 * Manages diagram layout lifecycle:
 * - Resolves diagram namespaces (defaults to ["default"], plus any expanded cross-namespaces)
 * - Keeps expanded namespaces in memory until app restart
 * - Calculates ELK layout (in a Web Worker) when the topology changes
 * - Computes upstream/downstream trace sets for the selected node
 * - Converts store nodes & edges to React Flow elements with per-ID caching
 */
export function useDiagramLayout(
  setNodes: (nodes: FlowNode[]) => void,
  setEdges: (edges: Edge[]) => void,
) {
  const isConnected = useClusterStore((s) => s.isConnected);
  const availableNamespaces = useClusterStore((s) => s.namespaces);
  const storeNodes = useDiagramStore((s) => s.nodes);
  const storeEdges = useDiagramStore((s) => s.edges);
  const selectedNamespaces = useDiagramStore((s) => s.selectedNamespaces);
  const selectedNodeId = useDiagramStore((s) => s.selectedNodeId);
  const highlightedNodeIds = useDiagramStore((s) => s.highlightedNodeIds);
  const visibleNodeTypes = useDiagramStore((s) => s.visibleNodeTypes);
  const fetchGraph = useDiagramStore((s) => s.fetchGraph);
  const expandNamespace = useDiagramStore((s) => s.expandNamespace);
  const setSelectedNamespaces = useDiagramStore((s) => s.setSelectedNamespaces);
  const removeNamespace = useDiagramStore((s) => s.removeNamespace);
  const setNodePositionsAndSizes = useDiagramStore((s) => s.setNodePositionsAndSizes);

  const { calculatePositions, isCalculating } = useLayout();

  const [cachedExtent, setCachedExtent] = useState(DEFAULT_EXTENT);
  const prevSignatureRef = useRef<string | null>(null);
  const layoutReadyRef = useRef(false);
  const [layoutVersion, setLayoutVersion] = useState(0);
  const nodeCacheRef = useRef(new Map<string, { key: string; node: FlowNode }>());

  const resetCanvasState = useCallback(() => {
    setNodes([]);
    setEdges([]);
    nodeCacheRef.current.clear();
    layoutReadyRef.current = false;
    prevSignatureRef.current = null;
  }, [setNodes, setEdges]);

  const applyNamespaceList = useCallback(
    (nextNamespaces: string[]) => {
      if (!isConnected || nextNamespaces.length === 0) return;
      const key = namespaceCacheKey(nextNamespaces);
      const hasCachedGraph = Boolean(
        key && useDiagramStore.getState().namespaceCache[key],
      );
      nodeCacheRef.current.clear();
      prevSignatureRef.current = null;
      if (!hasCachedGraph) {
        setNodes([]);
        setEdges([]);
        layoutReadyRef.current = false;
      } else {
        layoutReadyRef.current = true;
      }
      setSelectedNamespaces(nextNamespaces);
      fetchGraph(nextNamespaces);
    },
    [isConnected, setNodes, setEdges, setSelectedNamespaces, fetchGraph],
  );

  const handleNamespaceChange = useCallback(
    (namespace: string) => {
      if (
        selectedNamespaces.length === 1 &&
        selectedNamespaces[0] === namespace
      ) {
        return;
      }
      applyNamespaceList([namespace]);
    },
    [selectedNamespaces, applyNamespaceList],
  );

  const handleAddNamespace = useCallback(
    (namespace: string) => {
      if (!isConnected || !namespace || selectedNamespaces.includes(namespace)) {
        return;
      }
      // Keep existing graph visible; fetch only `namespace` and merge it in
      prevSignatureRef.current = null;
      void expandNamespace(namespace);
    },
    [isConnected, selectedNamespaces, expandNamespace],
  );

  const handleRemoveNamespace = useCallback(
    (namespace: string) => {
      if (!isConnected || selectedNamespaces.length <= 1) return;
      const next = selectedNamespaces.filter((ns) => ns !== namespace);
      const key = namespaceCacheKey(next);
      const hasCachedGraph = Boolean(
        key && useDiagramStore.getState().namespaceCache[key],
      );
      nodeCacheRef.current.clear();
      prevSignatureRef.current = null;
      layoutReadyRef.current = hasCachedGraph;
      removeNamespace(namespace);
      fetchGraph(next);
    },
    [isConnected, selectedNamespaces, removeNamespace, fetchGraph],
  );

  const handleRefresh = useCallback(() => {
    if (!isConnected) return;
    const nsList =
      selectedNamespaces.length > 0
        ? selectedNamespaces
        : [
            resolveDefaultDiagramNamespace(
              availableNamespaces,
              useClusterStore.getState().selectedNamespaces,
            ) ?? "default",
          ];
    if (selectedNamespaces.length === 0) {
      setSelectedNamespaces(nsList);
    }
    fetchGraph(nsList);
  }, [
    isConnected,
    selectedNamespaces,
    availableNamespaces,
    setSelectedNamespaces,
    fetchGraph,
  ]);

  // Initial fetch + watch cluster connection & namespace list changes
  useEffect(() => {
    const ensureNamespaceAndFetch = (
      connected: boolean,
      nsList: string[],
      fallbackList: string[],
      forceReset: boolean,
    ) => {
      // A different cluster (or the first one) invalidates the graph and the
      // namespace cache, whose keys are namespace names shared across clusters.
      const context = useClusterStore.getState().currentCluster?.context ?? null;
      if (connected && useDiagramStore.getState().bindContext(context)) {
        forceReset = true;
      }

      if (!connected) {
        if (forceReset) {
          resetCanvasState();
          setSelectedNamespaces([]);
        }
        return;
      }

      const currentDiagramNamespaces = useDiagramStore.getState().selectedNamespaces;
      if (currentDiagramNamespaces.length > 0 && !forceReset) {
        if (useDiagramStore.getState().nodes.length === 0) {
          fetchGraph(currentDiagramNamespaces);
        }
        return;
      }

      const defaultNs =
        resolveDefaultDiagramNamespace(nsList, fallbackList) ?? "default";
      resetCanvasState();
      setSelectedNamespaces([defaultNs]);
      fetchGraph([defaultNs]);
    };

    const initialState = useClusterStore.getState();
    if (initialState.isConnected) {
      preloadLayoutWorker();
    }
    ensureNamespaceAndFetch(
      initialState.isConnected,
      initialState.namespaces,
      initialState.selectedNamespaces,
      false,
    );

    let prevConnected = initialState.isConnected;
    let prevNamespaces = initialState.namespaces;
    let prevContext = initialState.currentCluster?.context ?? null;

    const unsub = useClusterStore.subscribe((state) => {
      const connChanged = state.isConnected !== prevConnected;
      const nsListChanged = state.namespaces !== prevNamespaces;
      const context = state.currentCluster?.context ?? null;
      const contextChanged = context !== prevContext;
      prevConnected = state.isConnected;
      prevNamespaces = state.namespaces;
      prevContext = context;

      if (connChanged || nsListChanged || contextChanged) {
        queueMicrotask(() => {
          if (state.isConnected) {
            preloadLayoutWorker();
          }
          ensureNamespaceAndFetch(
            state.isConnected,
            state.namespaces,
            state.selectedNamespaces,
            connChanged,
          );
        });
      }
    });

    return unsub;
    // eslint-disable-next-line react-hooks/exhaustive-deps -- subscribe once on mount
  }, []);

  // Calculate layout when the topology changes
  useEffect(() => {
    if (storeNodes.length === 0) {
      setNodes([]);
      setEdges([]);
      nodeCacheRef.current.clear();
      layoutReadyRef.current = false;
      prevSignatureRef.current = null;
      return;
    }

    const signature = topologySignature(storeNodes, storeEdges);
    if (signature === prevSignatureRef.current && layoutReadyRef.current) {
      return;
    }
    prevSignatureRef.current = signature;

    if (hasCompleteLayout(storeNodes)) {
      layoutReadyRef.current = true;
      setLayoutVersion((v) => v + 1);
      return;
    }

    calculatePositions(storeNodes, storeEdges).then(({ positions, sizes }) => {
      if (positions.size > 0) {
        setNodePositionsAndSizes(positions, sizes);
        layoutReadyRef.current = true;
        setLayoutVersion((v) => v + 1);
      }
    });
  }, [storeNodes, storeEdges, calculatePositions, setNodePositionsAndSizes, setNodes, setEdges]);

  const traceResult = useMemo(
    () => computeTraceGraph(selectedNodeId, storeNodes, storeEdges),
    [selectedNodeId, storeNodes, storeEdges],
  );

  const flowNodes = useMemo(
    () =>
      buildNodes(
        storeNodes,
        visibleNodeTypes,
        highlightedNodeIds,
        selectedNodeId,
        traceResult.tracedNodeIds,
        nodeCacheRef.current,
      ),
    // eslint-disable-next-line react-hooks/exhaustive-deps -- layoutVersion triggers rebuild after positions update
    [storeNodes, visibleNodeTypes, highlightedNodeIds, selectedNodeId, traceResult, layoutVersion],
  );

  const flowEdges = useMemo(
    () =>
      buildEdges(
        storeEdges,
        flowNodes,
        selectedNodeId !== null,
        traceResult.tracedEdgeIds,
      ),
    [storeEdges, flowNodes, selectedNodeId, traceResult],
  );

  const computedExtent = useMemo((): [[number, number], [number, number]] | null => {
    if (flowNodes.length === 0) return null;

    let minX = Infinity,
      minY = Infinity,
      maxX = -Infinity,
      maxY = -Infinity;

    for (const node of flowNodes) {
      if (!node.parentId) {
        const w = (node.style?.width as number) || 220;
        const h = (node.style?.height as number) || 100;
        minX = Math.min(minX, node.position.x);
        minY = Math.min(minY, node.position.y);
        maxX = Math.max(maxX, node.position.x + w);
        maxY = Math.max(maxY, node.position.y + h);
      }
    }

    if (minX === Infinity) return null;

    return [
      [minX - 1500, minY - 1000],
      [maxX + 500, maxY + 1000],
    ];
  }, [flowNodes]);

  useEffect(() => {
    if (computedExtent) {
      setCachedExtent(computedExtent);
    }
  }, [computedExtent]);

  useEffect(() => {
    if (layoutReadyRef.current && flowNodes.length > 0) {
      setNodes(flowNodes);
      setEdges(flowEdges);
    } else if (flowNodes.length === 0) {
      setNodes([]);
      setEdges([]);
    }
  }, [flowNodes, flowEdges, setNodes, setEdges]);

  return {
    handleRefresh,
    handleNamespaceChange,
    handleAddNamespace,
    handleRemoveNamespace,
    isCalculating,
    cachedExtent,
    tracedNodeCount: traceResult.tracedNodeIds.size,
  };
}

function buildNodes(
  storeNodes: StoreNodes,
  visibleNodeTypes: Set<string>,
  highlightedNodeIds: Set<string>,
  selectedNodeId: string | null,
  tracedNodeIds: Set<string>,
  cache: Map<string, { key: string; node: FlowNode }>,
) {
  const filteredNodes = storeNodes.filter((node) =>
    visibleNodeTypes.has(node.node_type),
  );

  const nodeMap = new Map(storeNodes.map((n) => [n.id, n]));
  const isTraceActive = selectedNodeId !== null;

  const getNodeNamespace = (node: StoreNodes[0]): string => {
    if (node.node_type === "namespace") return node.name;
    if (node.namespace) return node.namespace;
    let current = node;
    while (current.parent_id) {
      const parent = nodeMap.get(current.parent_id);
      if (!parent) break;
      if (parent.node_type === "namespace") return parent.name;
      current = parent;
    }
    return node.name;
  };

  const sortedNodes = [...filteredNodes].sort((a, b) => {
    const order = {
      namespace: 0,
      ingress: 1,
      service: 2,
      deployment: 3,
      pod: 4,
      external: 5,
    };
    return (
      (order[a.node_type as keyof typeof order] ?? 6) -
      (order[b.node_type as keyof typeof order] ?? 6)
    );
  });

  const visibleIdSet = new Set(sortedNodes.map((n) => n.id));
  const seen = new Set<string>();
  const result = sortedNodes.map((node) => {
    seen.add(node.id);
    const isHighlighted = highlightedNodeIds.has(node.id);
    const isSelected = selectedNodeId === node.id;
    const isTraced = isTraceActive && tracedNodeIds.has(node.id);
    const isDimmed = isTraceActive && !tracedNodeIds.has(node.id);
    const namespace = getNodeNamespace(node);
    const parentId =
      node.parent_id && visibleIdSet.has(node.parent_id)
        ? node.parent_id
        : undefined;

    const cacheKey = [
      node.name,
      node.node_type,
      namespace,
      node.status,
      node.ready_status ?? "",
      node.replicas ?? "",
      node.subtitle ?? "",
      node.child_count ?? "",
      node.is_group,
      node.position.x,
      node.position.y,
      node.width ?? "",
      node.height ?? "",
      parentId ?? "",
      isHighlighted,
      isSelected,
      isTraced,
      isDimmed,
    ].join(" ");

    const cached = cache.get(node.id);
    if (cached && cached.key === cacheKey) {
      return cached.node;
    }

    let nodeType: "group" | "resource";
    let data: FlowNodeData;

    if (node.is_group) {
      nodeType = "group";
      data = {
        name: node.name,
        nodeType: node.node_type,
        namespace,
        status: node.status,
        childCount: node.child_count,
        replicas: node.replicas,
        isHighlighted,
        isSelected,
        isTraced,
        isDimmed,
      };
    } else {
      nodeType = "resource";
      data = {
        name: node.name,
        nodeType: node.node_type,
        namespace,
        status: node.status,
        readyStatus: node.ready_status,
        replicas: node.replicas,
        subtitle: node.subtitle,
        isHighlighted,
        isSelected,
        isTraced,
        isDimmed,
      };
    }

    const built: FlowNode = {
      id: node.id,
      type: nodeType,
      position: node.position,
      data,
      style: node.is_group
        ? { width: node.width || 220, height: node.height || 100 }
        : undefined,
      parentId,
      ...(parentId && { extent: "parent" as const }),
    };
    cache.set(node.id, { key: cacheKey, node: built });
    return built;
  });

  if (cache.size > seen.size) {
    for (const id of cache.keys()) {
      if (!seen.has(id)) cache.delete(id);
    }
  }

  return result;
}

function buildEdges(
  storeEdges: GraphEdge[],
  flowNodes: FlowNode[],
  isTraceActive: boolean,
  tracedEdgeIds: Set<string>,
): Edge[] {
  const visibleIds = new Set(flowNodes.map((n) => n.id));

  return storeEdges
    .filter((edge) => visibleIds.has(edge.source) && visibleIds.has(edge.target))
    .map((edge) => {
      const isTraced = isTraceActive && tracedEdgeIds.has(edge.id);
      const isRoutes = edge.edge_type === "routes";
      const isCrossNs = edge.edge_type === "cross_namespace";
      const activeColor = isCrossNs
        ? "#f59e0b"
        : isRoutes
          ? "#3b82f6"
          : "#10b981";
      const idleColor = isCrossNs
        ? "#f59e0b"
        : isRoutes
          ? "#60a5fa"
          : "#64748b";
      const strokeColor = isTraced ? activeColor : idleColor;

      const opacity = !isTraceActive ? (isCrossNs ? 0.85 : 0.65) : isTraced ? 1 : 0.12;
      const strokeWidth = isTraced ? 2.5 : isCrossNs ? 2 : 1.5;
      const showLabel =
        edge.label &&
        ((!isTraceActive && (isRoutes || isCrossNs)) || isTraced);

      return {
        id: edge.id,
        source: edge.source,
        target: edge.target,
        type: "smoothstep",
        animated: isTraced || isCrossNs,
        label: showLabel ? edge.label ?? undefined : undefined,
        labelStyle: {
          fontSize: 11,
          fontWeight: 500,
          fill: isCrossNs ? "#d97706" : isTraced ? activeColor : "#94a3b8",
        },
        labelBgStyle: {
          fill: "var(--card)",
          fillOpacity: 0.9,
        },
        labelBgPadding: [4, 2] as [number, number],
        labelBgBorderRadius: 4,
        markerEnd: {
          type: MarkerType.ArrowClosed,
          width: 14,
          height: 14,
          color: strokeColor,
        },
        style: {
          stroke: strokeColor,
          strokeWidth,
          ...(isCrossNs ? { strokeDasharray: "6 4" } : {}),
          opacity,
          transition: "opacity 150ms ease, stroke-width 150ms ease",
        },
        zIndex: isTraced ? 10 : isCrossNs ? 5 : 0,
      };
    });
}
