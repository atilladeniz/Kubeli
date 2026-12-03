"use client";

/**
 * ResourceDiagram - Visual Kubernetes Resource Visualization & Tracing
 *
 * Architecture:
 *   Namespace selector (defaults to "default") + expandable cross-namespace links
 *   Ingress -> Service -> Deployment (GroupNode) -> Pod (ResourceNode) -> External
 *   Clicking a cross-namespace External box appends that namespace to the graph
 *   and persists in memory until app restart.
 *   Clicking any regular node highlights its upstream/downstream trace path.
 *
 * @see useDiagramLayout.ts for layout calculation and node/edge conversion
 * @see DiagramToolbar.tsx for namespace selector, chips, search, and refresh
 * @see DiagramLegend.tsx for status legend
 * @see CLAUDE.md for full documentation
 */

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  ReactFlow,
  ReactFlowProvider,
  Background,
  Controls,
  MiniMap,
  useNodesState,
  useEdgesState,
  type Node,
  type Edge,
  ConnectionLineType,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";

import { useDiagramStore } from "@/lib/stores/diagram-store";
import { useClusterStore } from "@/lib/stores/cluster-store";
import { useUIStore } from "@/lib/stores/ui-store";
import { ResourceNode, type ResourceNodeData } from "./nodes/ResourceNode";
import { GroupNode, type GroupNodeData } from "./nodes/GroupNode";
import { Card } from "@/components/ui/card";
import { ResourceError } from "@/components/features/resources/ResourceError";
import type { GraphNodeStatus, GraphNodeType } from "@/lib/types";
import { DiagramToolbar } from "./DiagramToolbar";
import { DiagramLegend } from "./DiagramLegend";
import { useDiagramLayout } from "./useDiagramLayout";

type FlowNodeData = Record<string, unknown> &
  (ResourceNodeData | GroupNodeData);

const nodeTypes = {
  resource: ResourceNode,
  group: GroupNode,
} as const;

function ResourceDiagramInner() {
  const isConnected = useClusterStore((s) => s.isConnected);
  const namespaces = useClusterStore((s) => s.namespaces);
  const resolvedTheme = useUIStore((s) => s.resolvedTheme);
  const storeNodes = useDiagramStore((s) => s.nodes);
  const storeEdges = useDiagramStore((s) => s.edges);
  const selectedNamespaces = useDiagramStore((s) => s.selectedNamespaces);
  const isLoading = useDiagramStore((s) => s.isLoading);
  const error = useDiagramStore((s) => s.error);
  const selectedNodeId = useDiagramStore((s) => s.selectedNodeId);
  const setSelectedNode = useDiagramStore((s) => s.setSelectedNode);
  const setSearchQuery = useDiagramStore((s) => s.setSearchQuery);

  const colorMode = resolvedTheme === "light" ? "light" : "dark";

  const [nodes, setNodes, onNodesChange] = useNodesState<Node<FlowNodeData>>([]);
  const [edges, setEdges, onEdgesChange] = useEdgesState<Edge>([]);
  const [searchInput, setSearchInput] = useState("");

  const {
    handleRefresh,
    handleNamespaceChange,
    handleAddNamespace,
    handleRemoveNamespace,
    isCalculating,
    cachedExtent,
    tracedNodeCount,
  } = useDiagramLayout(setNodes, setEdges);

  const defaultViewport = useMemo(() => ({ x: 90, y: 70, zoom: 0.75 }), []);

  const searchTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const handleSearch = useCallback(
    (value: string) => {
      setSearchInput(value);
      if (searchTimeoutRef.current) clearTimeout(searchTimeoutRef.current);
      searchTimeoutRef.current = setTimeout(() => {
        searchTimeoutRef.current = null;
        setSearchQuery(value);
      }, 300);
    },
    [setSearchQuery],
  );

  useEffect(() => {
    return () => {
      if (searchTimeoutRef.current) clearTimeout(searchTimeoutRef.current);
    };
  }, []);

  // Clear active trace on Escape key
  useEffect(() => {
    if (!selectedNodeId) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setSelectedNode(null);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [selectedNodeId, setSelectedNode]);

  const onNodeClick = useCallback(
    (_: React.MouseEvent, node: Node) => {
      const nodeData = node.data as { nodeType?: GraphNodeType; namespace?: string };
      if (nodeData.nodeType === "external" && nodeData.namespace) {
        handleAddNamespace(nodeData.namespace);
        return;
      }
      setSelectedNode(node.id === selectedNodeId ? null : node.id);
    },
    [selectedNodeId, setSelectedNode, handleAddNamespace],
  );

  const onPaneClick = useCallback(() => {
    if (selectedNodeId) {
      setSelectedNode(null);
    }
  }, [selectedNodeId, setSelectedNode]);

  const tracedNodeName = useMemo(() => {
    if (!selectedNodeId) return null;
    return storeNodes.find((n) => n.id === selectedNodeId)?.name ?? null;
  }, [selectedNodeId, storeNodes]);

  if (!isConnected) {
    return (
      <Card className="flex h-full items-center justify-center">
        <p className="text-muted-foreground">
          Connect to a cluster to view resource diagram
        </p>
      </Card>
    );
  }

  return (
    <Card
      className="flex flex-col overflow-hidden mx-4 mt-4 mb-6"
      style={{ height: "calc(100% - 2.5rem)" }}
    >
      <DiagramToolbar
        namespaces={namespaces}
        selectedNamespaces={selectedNamespaces}
        onSelectNamespace={handleNamespaceChange}
        onRemoveNamespace={handleRemoveNamespace}
        searchInput={searchInput}
        onSearch={handleSearch}
        onRefresh={handleRefresh}
        isLoading={isLoading}
        isCalculating={isCalculating}
        nodeCount={storeNodes.length}
        edgeCount={storeEdges.length}
        tracedNodeName={tracedNodeName}
        tracedCount={tracedNodeCount}
        onClearTrace={() => setSelectedNode(null)}
      />

      {error && <ResourceError error={error} onRetry={handleRefresh} />}

      <div className="flex-1">
        <ReactFlow
          nodes={nodes}
          edges={edges}
          onNodesChange={onNodesChange}
          onEdgesChange={onEdgesChange}
          onNodeClick={onNodeClick}
          onPaneClick={onPaneClick}
          nodeTypes={nodeTypes}
          onlyRenderVisibleElements
          connectionLineType={ConnectionLineType.SmoothStep}
          colorMode={colorMode}
          defaultViewport={defaultViewport}
          minZoom={0.3}
          maxZoom={1.5}
          translateExtent={cachedExtent}
          proOptions={{ hideAttribution: true }}
          zIndexMode="auto"
          panOnScroll
          zoomOnScroll={false}
          zoomOnPinch
          zoomOnDoubleClick={false}
          panOnDrag
          selectionOnDrag={false}
        >
          <Background gap={16} size={1} />
          <Controls showInteractive={false} showFitView={false} />
          <MiniMap
            nodeColor={(node) => {
              const status = (node.data as { status?: GraphNodeStatus }).status;
              switch (status) {
                case "healthy":
                  return "#10b981";
                case "warning":
                  return "#f59e0b";
                case "error":
                  return "#ef4444";
                default:
                  return "#6b7280";
              }
            }}
            maskColor="rgba(0, 0, 0, 0.2)"
            className="bg-card! border rounded-lg"
          />
        </ReactFlow>
      </div>

      <DiagramLegend />
    </Card>
  );
}

export function ResourceDiagram() {
  return (
    <ReactFlowProvider>
      <ResourceDiagramInner />
    </ReactFlowProvider>
  );
}
