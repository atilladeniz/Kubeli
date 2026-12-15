import { act } from "@testing-library/react";
import {
  useDiagramStore,
  resolveDefaultDiagramNamespace,
  computeTraceGraph,
  mergeNamespaceGraph,
} from "../diagram-store";

// Mock Tauri commands
const mockGenerateResourceGraph = jest.fn();

jest.mock("../../tauri/commands", () => ({
  generateResourceGraph: (namespaces: string[]) => mockGenerateResourceGraph(namespaces),
}));

// Test data
const mockGraphData = {
  nodes: [
    { id: "ns-1", name: "default", node_type: "namespace", parent_id: null },
    { id: "deploy-1", name: "nginx", node_type: "deployment", parent_id: "ns-1" },
    { id: "pod-1", name: "nginx-abc123", node_type: "pod", parent_id: "deploy-1" },
    { id: "pod-2", name: "nginx-def456", node_type: "pod", parent_id: "deploy-1" },
  ],
  edges: [
    { source: "ns-1", target: "deploy-1" },
    { source: "deploy-1", target: "pod-1" },
    { source: "deploy-1", target: "pod-2" },
  ],
  errors: [],
};

describe("DiagramStore", () => {
  beforeEach(() => {
    // Reset store state
    useDiagramStore.setState({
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
      visibleNodeTypes: new Set(["namespace", "ingress", "service", "deployment", "pod", "external"]),
    });

    jest.clearAllMocks();
  });

  describe("initial state", () => {
    it("should have empty nodes and edges", () => {
      const state = useDiagramStore.getState();
      expect(state.nodes).toEqual([]);
      expect(state.edges).toEqual([]);
    });

    it("should have all node types visible by default", () => {
      const visibleTypes = useDiagramStore.getState().visibleNodeTypes;
      expect(visibleTypes.has("namespace")).toBe(true);
      expect(visibleTypes.has("ingress")).toBe(true);
      expect(visibleTypes.has("service")).toBe(true);
      expect(visibleTypes.has("deployment")).toBe(true);
      expect(visibleTypes.has("pod")).toBe(true);
      expect(visibleTypes.has("external")).toBe(true);
    });
  });

  describe("fetchGraph", () => {
    it("carries over positions and sizes by id on refetch (no layout blanking)", async () => {
      mockGenerateResourceGraph.mockResolvedValue(mockGraphData);
      await act(async () => {
        await useDiagramStore.getState().fetchGraph();
      });

      // Simulate a completed layout
      act(() => {
        useDiagramStore.getState().setNodePositionsAndSizes(
          new Map([
            ["ns-1", { x: 10, y: 20 }],
            ["pod-1", { x: 30, y: 40 }],
          ]),
          new Map([["ns-1", { width: 300, height: 200 }]])
        );
      });

      // Refetch same topology plus one new node
      mockGenerateResourceGraph.mockResolvedValue({
        ...mockGraphData,
        nodes: [...mockGraphData.nodes, { id: "pod-3", name: "nginx-new", node_type: "pod", parent_id: "deploy-1" }],
      });
      await act(async () => {
        await useDiagramStore.getState().fetchGraph();
      });

      const nodes = useDiagramStore.getState().nodes;
      expect(nodes.find((n) => n.id === "ns-1")?.position).toEqual({ x: 10, y: 20 });
      expect(nodes.find((n) => n.id === "ns-1")?.width).toBe(300);
      expect(nodes.find((n) => n.id === "pod-1")?.position).toEqual({ x: 30, y: 40 });
      // Unknown node starts at origin until the layout worker places it
      expect(nodes.find((n) => n.id === "pod-3")?.position).toEqual({ x: 0, y: 0 });
    });

    it("should fetch and set graph data", async () => {
      mockGenerateResourceGraph.mockResolvedValue(mockGraphData);

      await act(async () => {
        await useDiagramStore.getState().fetchGraph();
      });

      const state = useDiagramStore.getState();
      expect(state.nodes).toHaveLength(4);
      expect(state.edges).toHaveLength(3);
      expect(state.isLoading).toBe(false);
      expect(state.error).toBeNull();
    });

    it("should fetch graph for specific namespaces", async () => {
      mockGenerateResourceGraph.mockResolvedValue(mockGraphData);

      await act(async () => {
        await useDiagramStore.getState().fetchGraph(["kube-system"]);
      });

      expect(mockGenerateResourceGraph).toHaveBeenCalledWith(["kube-system"]);
    });

    it("should set loading state while fetching", async () => {
      mockGenerateResourceGraph.mockImplementation(
        () => new Promise((resolve) => setTimeout(() => resolve(mockGraphData), 100))
      );

      const fetchPromise = useDiagramStore.getState().fetchGraph();
      expect(useDiagramStore.getState().isLoading).toBe(true);

      await act(async () => {
        await fetchPromise;
      });

      expect(useDiagramStore.getState().isLoading).toBe(false);
    });

    it("should handle fetch error", async () => {
      mockGenerateResourceGraph.mockRejectedValue(new Error("API error"));

      await act(async () => {
        await useDiagramStore.getState().fetchGraph();
      });

      const state = useDiagramStore.getState();
      expect(state.error).toMatchObject({ kind: "Unknown", message: "API error" });
      expect(state.isLoading).toBe(false);
      expect(state.nodes).toEqual([]);
    });

    it("should add position to nodes", async () => {
      mockGenerateResourceGraph.mockResolvedValue(mockGraphData);

      await act(async () => {
        await useDiagramStore.getState().fetchGraph();
      });

      const nodes = useDiagramStore.getState().nodes;
      nodes.forEach((node) => {
        expect(node.position).toEqual({ x: 0, y: 0 });
      });
    });
  });

  describe("setNodePositionsAndSizes", () => {
    beforeEach(async () => {
      mockGenerateResourceGraph.mockResolvedValue(mockGraphData);
      await act(async () => {
        await useDiagramStore.getState().fetchGraph();
      });
    });

    it("should update node positions", () => {
      const positions = new Map([
        ["ns-1", { x: 100, y: 50 }],
        ["deploy-1", { x: 150, y: 150 }],
      ]);
      const sizes = new Map<string, { width: number; height: number }>();

      act(() => {
        useDiagramStore.getState().setNodePositionsAndSizes(positions, sizes);
      });

      const nodes = useDiagramStore.getState().nodes;
      const ns1 = nodes.find((n) => n.id === "ns-1");
      const deploy1 = nodes.find((n) => n.id === "deploy-1");

      expect(ns1?.position).toEqual({ x: 100, y: 50 });
      expect(deploy1?.position).toEqual({ x: 150, y: 150 });
    });

    it("should update node sizes", () => {
      const positions = new Map<string, { x: number; y: number }>();
      const sizes = new Map([
        ["ns-1", { width: 200, height: 300 }],
        ["pod-1", { width: 100, height: 50 }],
      ]);

      act(() => {
        useDiagramStore.getState().setNodePositionsAndSizes(positions, sizes);
      });

      const nodes = useDiagramStore.getState().nodes;
      const ns1 = nodes.find((n) => n.id === "ns-1");
      const pod1 = nodes.find((n) => n.id === "pod-1");

      expect(ns1?.width).toBe(200);
      expect(ns1?.height).toBe(300);
      expect(pod1?.width).toBe(100);
      expect(pod1?.height).toBe(50);
    });
  });

  describe("setSelectedNode", () => {
    it("should set selected node", () => {
      act(() => {
        useDiagramStore.getState().setSelectedNode("pod-1");
      });

      expect(useDiagramStore.getState().selectedNodeId).toBe("pod-1");
    });

    it("should clear selected node when set to null", () => {
      useDiagramStore.setState({ selectedNodeId: "pod-1" });

      act(() => {
        useDiagramStore.getState().setSelectedNode(null);
      });

      expect(useDiagramStore.getState().selectedNodeId).toBeNull();
    });
  });

  describe("setSearchQuery", () => {
    beforeEach(async () => {
      mockGenerateResourceGraph.mockResolvedValue(mockGraphData);
      await act(async () => {
        await useDiagramStore.getState().fetchGraph();
      });
    });

    it("should set search query and highlight matching nodes", () => {
      act(() => {
        useDiagramStore.getState().setSearchQuery("nginx");
      });

      const state = useDiagramStore.getState();
      expect(state.searchQuery).toBe("nginx");
      expect(state.highlightedNodeIds.size).toBe(3); // nginx, nginx-abc123, nginx-def456
    });

    it("should be case insensitive", () => {
      act(() => {
        useDiagramStore.getState().setSearchQuery("NGINX");
      });

      expect(useDiagramStore.getState().highlightedNodeIds.size).toBe(3);
    });

    it("should clear highlights when query is empty", () => {
      useDiagramStore.setState({
        searchQuery: "nginx",
        highlightedNodeIds: new Set(["deploy-1"]),
      });

      act(() => {
        useDiagramStore.getState().setSearchQuery("");
      });

      const state = useDiagramStore.getState();
      expect(state.searchQuery).toBe("");
      expect(state.highlightedNodeIds.size).toBe(0);
    });
  });

  describe("toggleNodeTypeFilter", () => {
    it("should remove node type from filter", () => {
      act(() => {
        useDiagramStore.getState().toggleNodeTypeFilter("pod");
      });

      const visibleTypes = useDiagramStore.getState().visibleNodeTypes;
      expect(visibleTypes.has("pod")).toBe(false);
      expect(visibleTypes.has("namespace")).toBe(true);
      expect(visibleTypes.has("deployment")).toBe(true);
    });

    it("should add node type back to filter", () => {
      useDiagramStore.setState({
        visibleNodeTypes: new Set(["namespace", "deployment"]),
      });

      act(() => {
        useDiagramStore.getState().toggleNodeTypeFilter("pod");
      });

      expect(useDiagramStore.getState().visibleNodeTypes.has("pod")).toBe(true);
    });
  });

  describe("resetFilters", () => {
    it("should reset all filters to defaults", () => {
      useDiagramStore.setState({
        visibleNodeTypes: new Set(["namespace"]),
        searchQuery: "test",
        highlightedNodeIds: new Set(["pod-1"]),
      });

      act(() => {
        useDiagramStore.getState().resetFilters();
      });

      const state = useDiagramStore.getState();
      expect(state.visibleNodeTypes.size).toBe(6);
      expect(state.searchQuery).toBe("");
      expect(state.highlightedNodeIds.size).toBe(0);
    });
  });

  describe("clearGraph", () => {
    beforeEach(async () => {
      mockGenerateResourceGraph.mockResolvedValue(mockGraphData);
      await act(async () => {
        await useDiagramStore.getState().fetchGraph();
      });
      useDiagramStore.setState({
        selectedNodeId: "pod-1",
        searchQuery: "test",
        highlightedNodeIds: new Set(["pod-1"]),
      });
    });

    it("should clear all graph data", () => {
      act(() => {
        useDiagramStore.getState().clearGraph();
      });

      const state = useDiagramStore.getState();
      expect(state.nodes).toEqual([]);
      expect(state.edges).toEqual([]);
      expect(state.selectedNodeId).toBeNull();
      expect(state.searchQuery).toBe("");
      expect(state.highlightedNodeIds.size).toBe(0);
      expect(state.error).toBeNull();
    });
  });

  describe("resolveDefaultDiagramNamespace", () => {
    it("prefers default when present", () => {
      expect(resolveDefaultDiagramNamespace(["kube-system", "default", "app"])).toBe("default");
    });

    it("falls back to first available namespace when default is absent", () => {
      expect(resolveDefaultDiagramNamespace(["app-prod", "kube-system"])).toBe("app-prod");
    });

    it("uses fallbackNamespaces when availableNamespaces is empty", () => {
      expect(resolveDefaultDiagramNamespace([], ["team-a", "default"])).toBe("default");
      expect(resolveDefaultDiagramNamespace([], [])).toBeNull();
    });
  });

  describe("computeTraceGraph", () => {
    const traceNodes = [
      { id: "ing-1", parent_id: null },
      { id: "svc-1", parent_id: null },
      { id: "deploy-1", parent_id: null },
      { id: "pod-1", parent_id: "deploy-1" },
      { id: "pod-2", parent_id: "deploy-1" },
      { id: "svc-other", parent_id: null },
    ];
    const traceEdges = [
      { id: "e1", source: "ing-1", target: "svc-1" },
      { id: "e2", source: "svc-1", target: "pod-1" },
      { id: "e3", source: "svc-1", target: "pod-2" },
    ];

    it("traces upstream and parent deployment for a selected pod without sibling pods", () => {
      const { tracedNodeIds, tracedEdgeIds } = computeTraceGraph("pod-1", traceNodes, traceEdges);
      expect(tracedNodeIds).toEqual(new Set(["ing-1", "svc-1", "deploy-1", "pod-1"]));
      expect(tracedEdgeIds).toEqual(new Set(["e1", "e2"]));
    });

    it("traces upstream and downstream from a selected service", () => {
      const { tracedNodeIds, tracedEdgeIds } = computeTraceGraph("svc-1", traceNodes, traceEdges);
      expect(tracedNodeIds).toEqual(new Set(["ing-1", "svc-1", "deploy-1", "pod-1", "pod-2"]));
      expect(tracedEdgeIds).toEqual(new Set(["e1", "e2", "e3"]));
    });

    it("traces upstream services/ingresses from a selected deployment group", () => {
      const { tracedNodeIds, tracedEdgeIds } = computeTraceGraph("deploy-1", traceNodes, traceEdges);
      expect(tracedNodeIds).toEqual(new Set(["ing-1", "svc-1", "deploy-1", "pod-1", "pod-2"]));
      expect(tracedEdgeIds).toEqual(new Set(["e1", "e2", "e3"]));
    });
  });

  describe("namespaceCache & multi-namespace expansion", () => {
    it("hydrates cached nodes and positions immediately when switching back to a namespace", async () => {
      mockGenerateResourceGraph.mockResolvedValue(mockGraphData);
      await act(async () => {
        useDiagramStore.getState().setSelectedNamespaces(["default"]);
        await useDiagramStore.getState().fetchGraph(["default"]);
      });

      act(() => {
        useDiagramStore.getState().setNodePositionsAndSizes(
          new Map([["pod-1", { x: 120, y: 240 }]]),
          new Map([["deploy-1", { width: 250, height: 180 }]])
        );
      });

      // Switch to an uncached namespace
      act(() => {
        useDiagramStore.getState().setSelectedNamespaces(["kube-system"]);
      });
      expect(useDiagramStore.getState().nodes).toEqual([]);

      // Switch back to "default" — should restore cached nodes + positions synchronously
      act(() => {
        useDiagramStore.getState().setSelectedNamespaces(["default"]);
      });
      const restored = useDiagramStore.getState().nodes;
      expect(restored).toHaveLength(4);
      expect(restored.find((n) => n.id === "pod-1")?.position).toEqual({ x: 120, y: 240 });
      expect(restored.find((n) => n.id === "deploy-1")?.width).toBe(250);
    });

    it("adds and removes cross-namespaces while keeping at least one namespace", () => {
      act(() => {
        useDiagramStore.getState().setSelectedNamespaces(["default"]);
        useDiagramStore.getState().addNamespace("auth");
        useDiagramStore.getState().addNamespace("auth"); // duplicate ignored
      });
      expect(useDiagramStore.getState().selectedNamespaces).toEqual(["default", "auth"]);

      act(() => {
        useDiagramStore.getState().removeNamespace("auth");
        useDiagramStore.getState().removeNamespace("default"); // cannot remove last namespace
      });
      expect(useDiagramStore.getState().selectedNamespaces).toEqual(["default"]);
    });

    it("expandNamespace fetches only the added namespace and merges it without blanking existing nodes", async () => {
      mockGenerateResourceGraph
        .mockResolvedValueOnce({
          nodes: [
            { id: "svc-default-web", uid: "1", name: "web", namespace: "default", node_type: "service", status: "healthy", parent_id: null, ready_status: null, replicas: null, is_group: false, child_count: null },
            { id: "ext-auth-auth-svc", uid: "2", name: "auth-svc", namespace: "auth", node_type: "external", status: "unknown", parent_id: null, ready_status: null, replicas: null, is_group: false, child_count: null },
          ],
          edges: [
            { id: "edge-web-ext", source: "svc-default-web", target: "ext-auth-auth-svc", edge_type: "cross_namespace", label: "→ auth" },
          ],
          errors: [],
        })
        .mockResolvedValueOnce({
          nodes: [
            { id: "svc-auth-auth-svc", uid: "3", name: "auth-svc", namespace: "auth", node_type: "service", status: "healthy", parent_id: null, ready_status: null, replicas: null, is_group: false, child_count: null },
          ],
          edges: [],
          errors: [],
        });

      await act(async () => {
        useDiagramStore.getState().setSelectedNamespaces(["default"]);
        await useDiagramStore.getState().fetchGraph(["default"]);
      });

      await act(async () => {
        await useDiagramStore.getState().expandNamespace("auth");
      });

      // Only fetched ["auth"] on expansion, not ["default", "auth"]
      expect(mockGenerateResourceGraph).toHaveBeenNthCalledWith(2, ["auth"]);
      const state = useDiagramStore.getState();
      expect(state.selectedNamespaces).toEqual(["default", "auth"]);
      expect(state.nodes.some((n) => n.id === "ns-default")).toBe(true);
      expect(state.nodes.some((n) => n.id === "ns-auth")).toBe(true);
      expect(state.nodes.some((n) => n.id === "ext-auth-auth-svc")).toBe(false);
      expect(state.edges).toContainEqual(
        expect.objectContaining({
          source: "svc-default-web",
          target: "svc-auth-auth-svc",
        })
      );
    });

    it("mergeNamespaceGraph keeps existing graph when incoming namespace is empty", () => {
      const existingNodes = [
        { id: "svc-default-web", uid: "1", name: "web", namespace: "default", node_type: "service" as const, status: "healthy" as const, parent_id: null, ready_status: null, replicas: null, is_group: false, child_count: null, position: { x: 10, y: 20 } },
        { id: "ext-ns-empty", uid: "2", name: "empty", namespace: "empty", node_type: "external" as const, status: "unknown" as const, parent_id: null, ready_status: null, replicas: null, is_group: false, child_count: null, position: { x: 50, y: 20 } },
      ];
      const existingEdges = [
        { id: "e1", source: "ext-ns-empty", target: "svc-default-web", edge_type: "cross_namespace" as const, label: "from empty" },
      ];

      const merged = mergeNamespaceGraph(existingNodes, existingEdges, ["default"], "empty", {
        nodes: [],
        edges: [],
        errors: [],
      });

      expect(merged.nodes.some((n) => n.id === "ns-default")).toBe(true);
      expect(merged.nodes.some((n) => n.id === "ns-empty")).toBe(true);
      expect(merged.nodes.some((n) => n.id === "svc-default-web")).toBe(true);
      expect(merged.edges).toContainEqual(
        expect.objectContaining({ source: "ns-empty", target: "svc-default-web" })
      );
    });
  });
});

describe("DiagramStore cluster context", () => {
  beforeEach(() => {
    useDiagramStore.setState({
      nodes: [],
      edges: [],
      namespaceCache: {},
      graphContext: null,
      graphGeneration: 0,
      selectedNamespaces: [],
      isLoading: false,
      error: null,
    });
    mockGenerateResourceGraph.mockReset();
  });

  // Regression: cache keys are namespace names ("default"), which every
  // cluster has, so switching clusters kept showing the old cluster's graph.
  it("clears graph and namespace cache when the context changes", async () => {
    mockGenerateResourceGraph.mockResolvedValue(mockGraphData);
    useDiagramStore.getState().bindContext("cluster-a");
    await act(async () => {
      useDiagramStore.getState().setSelectedNamespaces(["default"]);
      await useDiagramStore.getState().fetchGraph(["default"]);
    });
    expect(useDiagramStore.getState().nodes.length).toBeGreaterThan(0);
    expect(useDiagramStore.getState().namespaceCache["default"]).toBeDefined();

    expect(useDiagramStore.getState().bindContext("cluster-a")).toBe(false);
    expect(useDiagramStore.getState().bindContext("cluster-b")).toBe(true);

    const state = useDiagramStore.getState();
    expect(state.nodes).toEqual([]);
    expect(state.namespaceCache).toEqual({});
    expect(state.selectedNamespaces).toEqual([]);
  });

  it("drops a fetch from the previous cluster that resolves after a switch", async () => {
    let resolveOld: (value: typeof mockGraphData) => void = () => {};
    mockGenerateResourceGraph.mockReturnValueOnce(
      new Promise((resolve) => {
        resolveOld = resolve;
      })
    );
    useDiagramStore.getState().bindContext("cluster-a");
    useDiagramStore.getState().setSelectedNamespaces(["default"]);
    const pending = useDiagramStore.getState().fetchGraph(["default"]);

    useDiagramStore.getState().bindContext("cluster-b");
    useDiagramStore.setState({ selectedNamespaces: ["default"] });
    await act(async () => {
      resolveOld(mockGraphData);
      await pending;
    });

    const state = useDiagramStore.getState();
    expect(state.nodes).toEqual([]);
    expect(state.namespaceCache).toEqual({});
  });
});
