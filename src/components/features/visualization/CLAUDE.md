# Resource Diagram (React Flow)

Visual resource diagram & tracing for Kubernetes resources within a selected namespace (defaults to `default`).

## Architecture

```
Ingress (ResourceNode) ──routes──▶ Service (ResourceNode) ──selects──▶ Pod (ResourceNode)
                                                                            ▲
                                                                Deployment (GroupNode)
```

## Key Files

| File | Description |
|------|-------------|
| `src/components/features/visualization/ResourceDiagram.tsx` | Main diagram component (click node to trace, click pane/Esc to clear) |
| `src/components/features/visualization/useDiagramLayout.ts` | Namespace resolution, node/edge conversion, trace computation, layout orchestration |
| `src/components/features/visualization/DiagramToolbar.tsx` | Namespace selector (defaults to `default`), search, refresh, active trace badge |
| `src/components/features/visualization/nodes/GroupNode.tsx` | Deployment/Namespace container node |
| `src/components/features/visualization/nodes/ResourceNode.tsx` | Ingress/Service/Pod card node |
| `src/lib/workers/layout-worker.ts` | ELK.js layout calculation (partitioned left-to-right tracing + compound groups) |
| `src/lib/hooks/useLayout.ts` | Layout hook wrapping the worker (token-guarded requests) |
| `src/lib/stores/diagram-store.ts` | Diagram state, `resolveDefaultDiagramNamespace`, `computeTraceGraph` |

## Design Decisions

1. **Single-Namespace Selector**: Toolbar has an independent namespace dropdown defaulting to `default` (or the first available namespace) so large clusters stay readable
2. **Tracing Edges + Sub-flows**: `Ingress -> Service -> Pod` connected by `smoothstep` edges while Pods remain grouped inside `Deployment` sub-flows
3. **Click-to-Trace**: Clicking a node highlights its directional upstream & downstream path (`computeTraceGraph`) and dims unrelated nodes/edges
4. **No Resize**: Group nodes are not resizable - sizes calculated by ELK layout
5. **No Automatic fitView**: Prevents jarring zoom animations on navigation/refresh
6. **Cached translateExtent**: Panning limits cached to prevent viewport jumps during refresh

## Viewport Behavior

- **defaultViewport**: `{ x: 90, y: 70, zoom: 0.75 }` - stable starting point
- **No fitView on navigation**: Component uses defaultViewport when mounted
- **No fitView on refresh**: Keeps current viewport position
- **translateExtent**: Limits panning to node bounds + 500px padding

## Preventing Flicker/Shifting

Key patterns to prevent visual issues during data refresh:

1. **Don't reset layoutCalculated immediately** - Keep old nodes visible
2. **Check for valid positions** before updating React Flow nodes
3. **Cache translateExtent** - Use last valid extent during refresh
4. **Position validation**: `(node.position.x !== 0 || node.position.y !== 0)`

## Dependencies

- `@xyflow/react` - React Flow v12
- `elkjs` - ELK layout algorithm (via Web Worker)
