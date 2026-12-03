import { calculateLayout } from "../layout-worker";
import type { GraphNode } from "../../types";

const node = (
  id: string,
  node_type: string,
  parent_id: string | null,
  is_group = false
): GraphNode =>
  ({
    id,
    name: id,
    node_type,
    parent_id,
    is_group,
    status: "healthy",
  }) as GraphNode;

describe("calculateLayout", () => {
  it("returns empty maps for empty input", async () => {
    const { positions, sizes } = await calculateLayout([], []);
    expect(positions.size).toBe(0);
    expect(sizes.size).toBe(0);
  });

  it("positions namespaces, deployments, pods and orphan pods", async () => {
    const nodes = [
      node("ns-1", "namespace", null, true),
      node("ns-2", "namespace", null, true),
      node("deploy-1", "deployment", "ns-1", true),
      node("pod-1", "pod", "deploy-1"),
      node("pod-2", "pod", "deploy-1"),
      // Orphan pod: parent is the namespace, not a deployment
      node("pod-orphan", "pod", "ns-1"),
    ];

    const { positions, sizes } = await calculateLayout(nodes, []);

    for (const id of ["ns-1", "ns-2", "deploy-1", "pod-1", "pod-2", "pod-orphan"]) {
      expect(positions.has(id)).toBe(true);
    }

    // Group sizes calculated for namespaces and the deployment
    expect(sizes.get("deploy-1")!.width).toBeGreaterThanOrEqual(200);
    expect(sizes.get("ns-1")!.width).toBeGreaterThanOrEqual(300);
    expect(sizes.get("ns-2")).toEqual({ width: 250, height: 100 });

    // Namespaces laid out side by side without overlap
    const ns1 = positions.get("ns-1")!;
    const ns2 = positions.get("ns-2")!;
    expect(Math.abs(ns2.x - ns1.x)).toBeGreaterThanOrEqual(sizes.get("ns-1")!.width);

    // Pods positioned inside the deployment (relative, inside padding)
    const pod1 = positions.get("pod-1")!;
    const pod2 = positions.get("pod-2")!;
    expect(pod1.x).toBeGreaterThanOrEqual(20);
    expect(pod1.y).toBeGreaterThanOrEqual(50);
    expect(pod1).not.toEqual(pod2);
  });

  it("lays out single-namespace tracing graph left-to-right (ingress -> service -> deployment -> pod)", async () => {
    const nodes = [
      node("ing-1", "ingress", null),
      node("svc-1", "service", null),
      node("deploy-1", "deployment", null, true),
      node("pod-1", "pod", "deploy-1"),
      node("pod-2", "pod", "deploy-1"),
    ];
    const edges = [
      { id: "e1", source: "ing-1", target: "svc-1", edge_type: "routes" as const, label: "/" },
      { id: "e2", source: "svc-1", target: "pod-1", edge_type: "selects" as const, label: "selects" },
      { id: "e3", source: "svc-1", target: "pod-2", edge_type: "selects" as const, label: "selects" },
    ];

    const { positions, sizes } = await calculateLayout(nodes, edges);

    const ingPos = positions.get("ing-1")!;
    const svcPos = positions.get("svc-1")!;
    const deployPos = positions.get("deploy-1")!;
    const pod1Pos = positions.get("pod-1")!;

    expect(ingPos.x).toBeLessThan(svcPos.x);
    expect(svcPos.x).toBeLessThan(deployPos.x);
    expect(sizes.get("deploy-1")!.width).toBeGreaterThanOrEqual(220);
    expect(pod1Pos.x).toBeGreaterThanOrEqual(16);
    expect(pod1Pos.y).toBeGreaterThanOrEqual(48);
  });

  it("places inbound external nodes on the left and outbound external nodes on the right", async () => {
    const nodes = [
      node("ext-in", "external", null),
      node("svc-1", "service", null),
      node("pod-1", "pod", null),
      node("ext-out", "external", null),
    ];
    const edges = [
      { id: "e1", source: "ext-in", target: "svc-1", edge_type: "cross_namespace" as const, label: "from gw" },
      { id: "e2", source: "svc-1", target: "pod-1", edge_type: "selects" as const, label: "selects" },
      { id: "e3", source: "pod-1", target: "ext-out", edge_type: "cross_namespace" as const, label: "→ auth" },
    ];

    const { positions } = await calculateLayout(nodes, edges);
    expect(positions.get("ext-in")!.x).toBeLessThan(positions.get("svc-1")!.x);
    expect(positions.get("pod-1")!.x).toBeLessThan(positions.get("ext-out")!.x);
  });
});
