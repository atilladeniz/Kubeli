"use client";

import { useState, useMemo } from "react";
import { useTranslations } from "next-intl";
import { Box, Copy, Trash2, Eye, FileText } from "lucide-react";
import { toast } from "sonner";
import { ResourceList } from "../../resources/ResourceList";
import {
  translateColumns,
  type SortDirection,
  type ContextMenuItemDef,
  type FilterOption,
  type Column,
  type TranslateFunc,
} from "../../resources/columns";
import { useResourceDetail } from "../context";
import { useRefreshOnDelete } from "@/lib/hooks/useRefreshOnDelete";
import type { ImagePatchTarget } from "@/lib/tauri/commands";
import { supportsAggregatedLogs } from "@/lib/hooks/useWorkloadLogs";
import { useOpenWorkloadLogsTab } from "@/lib/hooks/useOpenWorkloadLogsTab";

/**
 * Workloads whose container images can be retargeted in place.
 *
 * DeploymentsView has its own hand-written menu and adds the action there;
 * ReplicaSets and Jobs are excluded because their pod template is owned by a
 * controller and would be reverted.
 */
const IMAGE_PATCHABLE = new Set(["statefulset", "daemonset"]);

// Base resource type - all K8s resources have these
interface BaseResource {
  uid: string;
  name: string;
  namespace?: string;
}

import type { KubeliError } from "@/lib/types/errors";

// Hook result type
interface ResourceHookResult<T> {
  data: T[];
  isLoading: boolean;
  error: KubeliError | null;
  refresh: () => void;
  retry?: () => void;
}

// Configuration for creating a resource view
export interface ResourceViewConfig<T extends BaseResource> {
  // Data hook
  hook: (options?: {
    autoRefresh?: boolean;
    refreshInterval?: number;
    autoWatch?: boolean;
  }) => ResourceHookResult<T>;

  // Whether to start a real-time watch (only for hooks with supportsWatch).
  // autoRefresh stays on as the polling fallback: useK8sResource pauses the
  // interval while the watch is live and resumes it if the watch fails.
  autoWatch?: boolean;

  // Column definitions
  columns: Column<T>[];

  // Translation keys
  titleKey: string;
  emptyMessageKey: string;

  // Resource type for API calls (e.g., "configmap", "secret")
  resourceType: string;

  // Whether resource is namespaced (default: true)
  namespaced?: boolean;

  // Default sort settings
  defaultSortKey?: string;
  defaultSortDirection?: SortDirection;

  // Optional filter options
  filterOptions?: FilterOption<T>[];

  // Optional: Additional context menu items (inserted before Copy/Delete)
  additionalMenuItems?: (resource: T, refresh: () => void, t: TranslateFunc) => ContextMenuItemDef[];

  // Optional: Skip delete action (for read-only resources like EndpointSlices)
  hideDelete?: boolean;

  // Optional: Custom copy items beyond just name
  copyItems?: { label: string; getValue: (resource: T) => string }[];
}

/**
 * Factory function to create simple resource list views.
 * Reduces boilerplate for views that follow the standard pattern:
 * - Fetch data with hook
 * - Display in ResourceList
 * - Context menu with View Details, Copy, Delete
 */
export function createResourceView<T extends BaseResource>(
  config: ResourceViewConfig<T>
) {
  const {
    hook,
    columns,
    titleKey,
    emptyMessageKey,
    resourceType,
    namespaced = true,
    defaultSortKey = "created_at",
    defaultSortDirection = "desc",
    filterOptions,
    additionalMenuItems,
    hideDelete = false,
    copyItems = [],
    autoWatch = false,
  } = config;

  return function ResourceView() {
    const t = useTranslations();
    const openWorkloadLogsTab = useOpenWorkloadLogsTab();
    const { data, isLoading, error, refresh, retry } = hook({
      autoWatch,
      autoRefresh: true,
      refreshInterval: 30000,
    });
    const { openResourceDetail, handleDeleteFromContext, handleSetImageFromContext } =
      useResourceDetail();
    const [sortKey, setSortKey] = useState<string | null>(defaultSortKey);
    const [sortDirection, setSortDirection] = useState<SortDirection>(defaultSortDirection);

    // Refresh when a resource is deleted from detail panel
    useRefreshOnDelete(refresh);

    const translatedColumns = useMemo(
      () => translateColumns(columns, t),
      [t]
    );

    const translatedFilterOptions = useMemo(() => {
      if (!filterOptions) return undefined;
      return filterOptions.map(opt => ({
        ...opt,
        label: t(opt.label) || opt.label,
      }));
    }, [t]);

    const getContextMenu = (resource: T): ContextMenuItemDef[] => {
      const items: ContextMenuItemDef[] = [
        {
          label: t("common.viewDetails"),
          icon: <Eye className="size-4" />,
          onClick: () => openResourceDetail(
            resourceType,
            resource.name,
            namespaced ? resource.namespace : undefined
          ),
        },
      ];

      // Aggregated logs across the workload's pods
      if (supportsAggregatedLogs(resourceType) && resource.namespace) {
        items.push({
          label: t("logs.viewLogs"),
          icon: <FileText className="size-4" />,
          onClick: () =>
            openWorkloadLogsTab(resourceType, resource.name, resource.namespace!),
        });
      }

      // Set Image, for workloads whose pod template can be patched
      if (IMAGE_PATCHABLE.has(resourceType) && resource.namespace) {
        items.push({
          label: t("workloads.setImage"),
          icon: <Box className="size-4" />,
          onClick: () =>
            handleSetImageFromContext(
              resourceType as ImagePatchTarget,
              resource.name,
              resource.namespace!,
              refresh
            ),
        });
      }

      // Add custom menu items if provided
      if (additionalMenuItems) {
        items.push({ separator: true, label: "", onClick: () => {} });
        items.push(...additionalMenuItems(resource, refresh, t));
      }

      items.push({ separator: true, label: "", onClick: () => {} });

      // Copy name
      items.push({
        label: t("common.copyName"),
        icon: <Copy className="size-4" />,
        onClick: () => {
          navigator.clipboard.writeText(resource.name);
          toast.success(t("common.copiedToClipboard"), { description: resource.name });
        },
      });

      // Additional copy items
      for (const copyItem of copyItems) {
        const value = copyItem.getValue(resource);
        if (value) {
          items.push({
            label: copyItem.label,
            icon: <Copy className="size-4" />,
            onClick: () => {
              navigator.clipboard.writeText(value);
              toast.success(t("common.copiedToClipboard"), { description: value });
            },
          });
        }
      }

      // Delete action
      if (!hideDelete) {
        items.push({ separator: true, label: "", onClick: () => {} });
        items.push({
          label: t("common.delete"),
          icon: <Trash2 className="size-4" />,
          onClick: () => handleDeleteFromContext(
            resourceType,
            resource.name,
            namespaced ? resource.namespace : undefined,
            refresh
          ),
          variant: "destructive",
        });
      }

      return items;
    };

    return (
      <ResourceList
        title={t(titleKey)}
        data={data}
        columns={translatedColumns}
        isLoading={isLoading}
        error={error}
        onRefresh={refresh}
        onRetry={retry}
        getRowKey={(r) => r.uid}
        getRowNamespace={namespaced ? (r) => r.namespace || "" : undefined}
        emptyMessage={t(emptyMessageKey)}
        contextMenuItems={getContextMenu}
        onRowClick={(resource) => openResourceDetail(
          resourceType,
          resource.name,
          namespaced ? resource.namespace : undefined
        )}
        onViewLogs={
          supportsAggregatedLogs(resourceType)
            ? (resource) => {
                if (resource.namespace) {
                  openWorkloadLogsTab(resourceType, resource.name, resource.namespace);
                }
              }
            : undefined
        }
        canViewLogs={
          supportsAggregatedLogs(resourceType)
            ? (resource) => Boolean(resource.namespace)
            : undefined
        }
        filterOptions={translatedFilterOptions}
        sortKey={sortKey}
        sortDirection={sortDirection}
        onSortChange={(key, dir) => { setSortKey(key); setSortDirection(dir); }}
      />
    );
  };
}
