import type ElkConstructor from "elkjs/lib/elk-api";
import type { ElkNode } from "elkjs/lib/elk-api";
import type { GraphNode, GraphEdge } from "../types";

/**
 * ELK layout via elkjs's supported worker mode: elk-api runs here (main
 * thread, cheap orchestration only), the heavy layout solving happens in
 * ELK's own worker (elk-worker.min.js). Running elk.bundled.js INSIDE a
 * custom worker does not work — its FakeWorker export is unavailable in
 * worker contexts by design ("o is not a constructor" on load).
 */
let elkPromise: Promise<InstanceType<typeof ElkConstructor>> | null = null;

function getElk(): Promise<InstanceType<typeof ElkConstructor>> {
  if (!elkPromise) {
    elkPromise = (async () => {
      if (typeof Worker !== "undefined") {
        const [{ default: ELK }, { default: workerUrl }] = await Promise.all([
          import("elkjs/lib/elk-api.js"),
          import("elkjs/lib/elk-worker.min.js?url"),
        ]);
        // ponytail: one shared worker for the app lifetime; terminate/respawn
        // only worth it if idle memory ever becomes a complaint.
        // elk-worker.min.js is UMD — must stay a classic worker, never module.
        return new ELK({
          workerFactory: () => new Worker(workerUrl, { type: "classic" }),
        });
      }
      // jsdom/SSR: no Worker — synchronous bundled fallback (tests).
      // @vite-ignore keeps the 1.4 MB bundle out of dist; this path never
      // runs in the browser.
      const { default: ELKBundled } = await import(
        /* @vite-ignore */ "elkjs/lib/elk.bundled.js"
      );
      return new ELKBundled();
    })();
  }
  return elkPromise;
}

/**
 * Eagerly load and initialize the ELK Web Worker in the background so it is
 * ready by the time Kubernetes graph data arrives from the Rust backend.
 */
export function preloadLayoutWorker(): void {
  if (typeof Worker !== "undefined") {
    void getElk();
  }
}

const NODE_DIMENSIONS: Record<string, { width: number; height: number }> = {
  namespace: { width: 200, height: 60 },
  ingress: { width: 210, height: 76 },
  service: { width: 210, height: 76 },
  external: { width: 210, height: 84 },
  deployment: { width: 200, height: 60 },
  pod: { width: 205, height: 64 },
};

const TRACING_GROUP_PADDING = { top: 48, left: 16, bottom: 16, right: 16 };
const NAMESPACE_TRACING_PADDING = { top: 56, left: 24, bottom: 24, right: 24 };

// Padding inside group nodes
const GROUP_PADDING = {
  deployment: { top: 50, left: 20, right: 20, bottom: 20 },
  namespace: { top: 60, left: 30, right: 30, bottom: 30 },
};

const NAMESPACE_SPACING = 80; // Horizontal space between namespaces

interface LayoutResult {
  positions: Map<string, { x: number; y: number }>;
  sizes: Map<string, { width: number; height: number }>;
}

export async function calculateLayout(
  nodes: GraphNode[],
  edges: GraphEdge[]
): Promise<LayoutResult> {
  const positions = new Map<string, { x: number; y: number }>();
  const sizes = new Map<string, { width: number; height: number }>();

  if (nodes.length === 0) {
    return { positions, sizes };
  }

  const elk = await getElk();

  const namespaces = nodes.filter((n) => n.node_type === "namespace");
  const hasTracingFeatures =
    edges.length > 0 ||
    nodes.some(
      (n) =>
        n.node_type === "ingress" ||
        n.node_type === "service" ||
        n.node_type === "external"
    );

  if (namespaces.length === 0 || hasTracingFeatures) {
    return calculateTracingLayout(elk, nodes, edges, namespaces.length > 0);
  }
  const deployments = nodes.filter((n) => n.node_type === "deployment");
  const pods = nodes.filter((n) => n.node_type === "pod");

  // Build parent-child relationships
  const podsByDeployment = new Map<string, GraphNode[]>();
  const orphanPodsByNamespace = new Map<string, GraphNode[]>();
  const deploymentsByNamespace = new Map<string, GraphNode[]>();

  // Group deployments by namespace
  for (const deploy of deployments) {
    if (deploy.parent_id) {
      const existing = deploymentsByNamespace.get(deploy.parent_id) || [];
      existing.push(deploy);
      deploymentsByNamespace.set(deploy.parent_id, existing);
    }
  }

  const deploymentIds = new Set(deployments.map((d) => d.id));

  // Group pods by deployment or namespace (orphans)
  for (const pod of pods) {
    if (pod.parent_id) {
      // Check if parent is a deployment
      if (deploymentIds.has(pod.parent_id)) {
        const existing = podsByDeployment.get(pod.parent_id) || [];
        existing.push(pod);
        podsByDeployment.set(pod.parent_id, existing);
      } else {
        // Parent is namespace (orphan pod)
        const existing = orphanPodsByNamespace.get(pod.parent_id) || [];
        existing.push(pod);
        orphanPodsByNamespace.set(pod.parent_id, existing);
      }
    }
  }

  // Step 1: Calculate deployment sizes based on their pods.
  // Sub-layouts are independent — run them concurrently instead of awaiting
  // each one; each iteration writes only its own deployment's keys.
  const deploymentSizes = new Map<string, { width: number; height: number }>();

  await Promise.all(deployments.map(async (deploy) => {
    const deployPods = podsByDeployment.get(deploy.id) || [];
    const padding = GROUP_PADDING.deployment;

    if (deployPods.length === 0) {
      // Empty deployment - minimum size
      deploymentSizes.set(deploy.id, { width: 200, height: 80 });
      return;
    }

    // Create ELK graph for pods inside deployment
    const elkPods: ElkNode[] = deployPods.map((pod) => ({
      id: pod.id,
      width: NODE_DIMENSIONS.pod.width,
      height: NODE_DIMENSIONS.pod.height,
    }));

    const deployGraph: ElkNode = {
      id: `layout-${deploy.id}`,
      layoutOptions: {
        "elk.algorithm": "layered",
        "elk.direction": "DOWN",
        "elk.spacing.nodeNode": "20",
        "elk.layered.spacing.nodeNodeBetweenLayers": "30",
      },
      children: elkPods,
      edges: [],
    };

    try {
      const layouted = await elk.layout(deployGraph);

      // Calculate bounds
      let maxX = 0,
        maxY = 0;
      if (layouted.children) {
        for (const child of layouted.children) {
          maxX = Math.max(maxX, (child.x || 0) + (child.width || 0));
          maxY = Math.max(maxY, (child.y || 0) + (child.height || 0));
        }

        // Store pod positions relative to deployment
        for (const child of layouted.children) {
          positions.set(child.id, {
            x: padding.left + (child.x || 0),
            y: padding.top + (child.y || 0),
          });
        }
      }

      const deployWidth = Math.max(200, maxX + padding.left + padding.right);
      const deployHeight = Math.max(80, maxY + padding.top + padding.bottom);
      deploymentSizes.set(deploy.id, { width: deployWidth, height: deployHeight });
    } catch {
      // Fallback: grid layout
      const cols = Math.min(2, deployPods.length);
      const rows = Math.ceil(deployPods.length / cols);

      deployPods.forEach((pod, i) => {
        const col = i % cols;
        const row = Math.floor(i / cols);
        positions.set(pod.id, {
          x: padding.left + col * (NODE_DIMENSIONS.pod.width + 15),
          y: padding.top + row * (NODE_DIMENSIONS.pod.height + 15),
        });
      });

      const deployWidth = padding.left + padding.right + cols * (NODE_DIMENSIONS.pod.width + 15);
      const deployHeight = padding.top + padding.bottom + rows * (NODE_DIMENSIONS.pod.height + 15);
      deploymentSizes.set(deploy.id, { width: deployWidth, height: deployHeight });
    }
  }));

  // Step 2: Layout each namespace with deployments and orphan pods
  let currentX = 0;

  for (const ns of namespaces) {
    const nsDeployments = deploymentsByNamespace.get(ns.id) || [];
    const nsOrphanPods = orphanPodsByNamespace.get(ns.id) || [];
    const padding = GROUP_PADDING.namespace;

    positions.set(ns.id, { x: currentX, y: 0 });

    if (nsDeployments.length === 0 && nsOrphanPods.length === 0) {
      // Empty namespace
      sizes.set(ns.id, { width: 250, height: 100 });
      currentX += 250 + NAMESPACE_SPACING;
      continue;
    }

    // Create ELK nodes for deployments (using calculated sizes)
    const elkChildren: ElkNode[] = [];

    for (const deploy of nsDeployments) {
      const deploySize = deploymentSizes.get(deploy.id) || { width: 200, height: 80 };
      elkChildren.push({
        id: deploy.id,
        width: deploySize.width,
        height: deploySize.height,
      });
    }

    // Add orphan pods as direct children
    for (const pod of nsOrphanPods) {
      elkChildren.push({
        id: pod.id,
        width: NODE_DIMENSIONS.pod.width,
        height: NODE_DIMENSIONS.pod.height,
      });
    }

    const nsGraph: ElkNode = {
      id: `layout-${ns.id}`,
      layoutOptions: {
        "elk.algorithm": "layered",
        "elk.direction": "DOWN",
        "elk.spacing.nodeNode": "40",
        "elk.layered.spacing.nodeNodeBetweenLayers": "50",
      },
      children: elkChildren,
      edges: [],
    };

    try {
      const layouted = await elk.layout(nsGraph);

      let maxX = 0,
        maxY = 0;
      if (layouted.children) {
        for (const child of layouted.children) {
          maxX = Math.max(maxX, (child.x || 0) + (child.width || 0));
          maxY = Math.max(maxY, (child.y || 0) + (child.height || 0));

          // Set position relative to namespace
          positions.set(child.id, {
            x: padding.left + (child.x || 0),
            y: padding.top + (child.y || 0),
          });

          // Store deployment sizes for React Flow (map lookup; orphan pods
          // simply have no entry)
          const deploySize = deploymentSizes.get(child.id);
          if (deploySize) {
            sizes.set(child.id, deploySize);
          }
        }
      }

      const nsWidth = Math.max(300, maxX + padding.left + padding.right);
      const nsHeight = Math.max(150, maxY + padding.top + padding.bottom);
      sizes.set(ns.id, { width: nsWidth, height: nsHeight });
      currentX += nsWidth + NAMESPACE_SPACING;
    } catch {
      // Fallback: vertical stack
      let yOffset = padding.top;

      for (const deploy of nsDeployments) {
        const deploySize = deploymentSizes.get(deploy.id) || { width: 200, height: 80 };
        positions.set(deploy.id, { x: padding.left, y: yOffset });
        sizes.set(deploy.id, deploySize);
        yOffset += deploySize.height + 30;
      }

      for (const pod of nsOrphanPods) {
        positions.set(pod.id, { x: padding.left, y: yOffset });
        yOffset += NODE_DIMENSIONS.pod.height + 15;
      }

      const nsWidth = 350;
      const nsHeight = yOffset + padding.bottom;
      sizes.set(ns.id, { width: nsWidth, height: nsHeight });
      currentX += nsWidth + NAMESPACE_SPACING;
    }
  }

  return { positions, sizes };
}

function getTracingPartition(
  node: GraphNode,
  inboundExternalIds: Set<string>
): string {
  switch (node.node_type) {
    case "ingress":
      return "0";
    case "external":
      return inboundExternalIds.has(node.id) ? "0" : "3";
    case "service":
      return "1";
    default:
      return "2";
  }
}

/**
 * Unified Left-to-Right hierarchical ELK layout for:
 * - Single-namespace tracing (`Ingress -> Service -> Deployment(Pods) -> External`)
 * - Multi-namespace tracing (`Namespace(Ingress -> Service -> Deployment(Pods))` + cross-ns edges)
 */
async function calculateTracingLayout(
  elk: InstanceType<typeof ElkConstructor>,
  nodes: GraphNode[],
  edges: GraphEdge[],
  isMultiNamespace = false
): Promise<LayoutResult> {
  const positions = new Map<string, { x: number; y: number }>();
  const sizes = new Map<string, { width: number; height: number }>();

  const nodeIds = new Set(nodes.map((n) => n.id));
  const nodeById = new Map(nodes.map((n) => [n.id, n]));
  const childrenByParent = new Map<string, GraphNode[]>();
  const topLevelNodes: GraphNode[] = [];

  for (const node of nodes) {
    if (node.parent_id && nodeIds.has(node.parent_id)) {
      const list = childrenByParent.get(node.parent_id) || [];
      list.push(node);
      childrenByParent.set(node.parent_id, list);
    } else {
      topLevelNodes.push(node);
    }
  }

  // External nodes with outgoing edges (and no incoming edges) represent inbound
  // traffic from another namespace -> place on the left (partition 0).
  const hasIncoming = new Set(edges.map((e) => e.target));
  const hasOutgoing = new Set(edges.map((e) => e.source));
  const inboundExternalIds = new Set(
    nodes
      .filter(
        (n) =>
          n.node_type === "external" &&
          hasOutgoing.has(n.id) &&
          !hasIncoming.has(n.id)
      )
      .map((n) => n.id)
  );

  const buildElkNode = (node: GraphNode, includePartition: boolean): ElkNode => {
    const partition = getTracingPartition(node, inboundExternalIds);
    const children = childrenByParent.get(node.id) || [];

    if (node.is_group) {
      const padding =
        node.node_type === "namespace"
          ? NAMESPACE_TRACING_PADDING
          : TRACING_GROUP_PADDING;
      if (children.length > 0) {
        const layoutOptions: Record<string, string> = {
          "elk.padding": `[top=${padding.top},left=${padding.left},bottom=${padding.bottom},right=${padding.right}]`,
        };
        if (node.node_type === "namespace") {
          layoutOptions["elk.partitioning.activate"] = "true";
        } else if (includePartition) {
          layoutOptions["elk.partitioning.partition"] = partition;
        }
        return {
          id: node.id,
          layoutOptions,
          children: children.map((child) =>
            buildElkNode(child, node.node_type === "namespace")
          ),
        };
      }
      const layoutOptions: Record<string, string> = {};
      if (includePartition && node.node_type !== "namespace") {
        layoutOptions["elk.partitioning.partition"] = partition;
      }
      return {
        id: node.id,
        width: node.node_type === "namespace" ? 250 : 220,
        height: node.node_type === "namespace" ? 120 : 80,
        ...(Object.keys(layoutOptions).length > 0 ? { layoutOptions } : {}),
      };
    }

    const dims = NODE_DIMENSIONS[node.node_type] || NODE_DIMENSIONS.pod;
    return {
      id: node.id,
      width: dims.width,
      height: dims.height,
      ...(includePartition
        ? { layoutOptions: { "elk.partitioning.partition": partition } }
        : {}),
    };
  };

  const elkChildren: ElkNode[] = topLevelNodes.map((node) =>
    buildElkNode(node, !isMultiNamespace || node.node_type === "external")
  );

  const elkEdges = edges
    .filter((e) => nodeIds.has(e.source) && nodeIds.has(e.target))
    .map((e) => ({
      id: e.id,
      sources: [e.source],
      targets: [e.target],
    }));

  const rootLayoutOptions: Record<string, string> = {
    "elk.algorithm": "layered",
    "elk.direction": "RIGHT",
    "elk.hierarchyHandling": "INCLUDE_CHILDREN",
    "elk.spacing.nodeNode": isMultiNamespace ? "40" : "30",
    "elk.layered.spacing.nodeNodeBetweenLayers": isMultiNamespace ? "80" : "90",
  };
  if (!isMultiNamespace) {
    rootLayoutOptions["elk.partitioning.activate"] = "true";
  }

  const rootGraph: ElkNode = {
    id: "tracing-root",
    layoutOptions: rootLayoutOptions,
    children: elkChildren,
    edges: elkEdges,
  };

  const collectLayouted = (elkNode: ElkNode) => {
    for (const child of elkNode.children || []) {
      positions.set(child.id, { x: child.x ?? 0, y: child.y ?? 0 });
      const orig = nodeById.get(child.id);
      if (orig?.is_group) {
        sizes.set(child.id, {
          width: Math.max(220, child.width ?? 232),
          height: Math.max(80, child.height ?? 120),
        });
      }
      if (child.children && child.children.length > 0) {
        collectLayouted(child);
      }
    }
  };

  try {
    const layouted = await elk.layout(rootGraph);
    collectLayouted(layouted);
    return { positions, sizes };
  } catch {
    // Recursive fallback so multi-level groups (Namespace -> Deployment -> Pod)
    // always receive valid positions and sizes even if ELK throws.
    const layoutGroupFallback = (group: GraphNode): { width: number; height: number } => {
      const padding =
        group.node_type === "namespace"
          ? NAMESPACE_TRACING_PADDING
          : TRACING_GROUP_PADDING;
      const children = childrenByParent.get(group.id) || [];
      if (children.length === 0) {
        const size =
          group.node_type === "namespace"
            ? { width: 250, height: 120 }
            : { width: 220, height: 80 };
        sizes.set(group.id, size);
        return size;
      }

      let childY = padding.top;
      let maxChildWidth = 205;
      for (const child of children) {
        positions.set(child.id, { x: padding.left, y: childY });
        if (child.is_group) {
          const childSize = layoutGroupFallback(child);
          maxChildWidth = Math.max(maxChildWidth, childSize.width);
          childY += childSize.height + 24;
        } else {
          const dims = NODE_DIMENSIONS[child.node_type] || NODE_DIMENSIONS.pod;
          maxChildWidth = Math.max(maxChildWidth, dims.width);
          childY += dims.height + 16;
        }
      }
      const size = {
        width: maxChildWidth + padding.left + padding.right,
        height: childY + padding.bottom,
      };
      sizes.set(group.id, size);
      return size;
    };

    const columnX = [20, 320, 620, 920];
    const columnY = [20, 20, 20, 20];
    let multiNsX = 20;

    for (const node of topLevelNodes) {
      if (isMultiNamespace) {
        positions.set(node.id, { x: multiNsX, y: 20 });
        if (node.is_group) {
          const size = layoutGroupFallback(node);
          multiNsX += size.width + 60;
        } else {
          const dims = NODE_DIMENSIONS[node.node_type] || NODE_DIMENSIONS.pod;
          multiNsX += dims.width + 60;
        }
        continue;
      }

      const col = Number(getTracingPartition(node, inboundExternalIds));
      const x = columnX[col] ?? 620;
      const y = columnY[col] ?? 20;
      positions.set(node.id, { x, y });

      if (node.is_group) {
        const size = layoutGroupFallback(node);
        columnY[col] = y + size.height + 30;
      } else {
        const dims = NODE_DIMENSIONS[node.node_type] || NODE_DIMENSIONS.pod;
        columnY[col] = y + dims.height + 30;
      }
    }
    return { positions, sizes };
  }
}
