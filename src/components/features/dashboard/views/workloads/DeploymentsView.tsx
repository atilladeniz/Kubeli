"use client";

import { useState } from "react";
import { useTranslations } from "next-intl";
import { Box, Copy, Trash2, Eye, Scale, RefreshCw, Star, FileText } from "lucide-react";
import { cn } from "@/lib/utils";
import { toast } from "sonner";
import { useDeployments } from "@/lib/hooks/useK8sResources";
import { useRefreshOnDelete } from "@/lib/hooks/useRefreshOnDelete";
import { useClusterStore } from "@/lib/stores/cluster-store";
import { useFavoritesStore } from "@/lib/stores/favorites-store";
import { ResourceList } from "../../../resources/ResourceList";
import {
  deploymentColumns,
  translateColumns,
  type SortDirection,
  type ContextMenuItemDef,
} from "../../../resources/columns";
import { useResourceDetail } from "../../context";
import { useOpenWorkloadLogsTab } from "@/lib/hooks/useOpenWorkloadLogsTab";
import type { DeploymentInfo } from "@/lib/types";

export function DeploymentsView() {
  const t = useTranslations();
  // autoRefresh stays on as the polling fallback: useK8sResource pauses the
  // interval while the watch is live and resumes it if the watch fails.
  const { data, isLoading, error, refresh, retry } = useDeployments({
    autoWatch: true,
    autoRefresh: true,
    refreshInterval: 30000,
  });
  const {
    openResourceDetail,
    handleDeleteFromContext,
    handleScaleFromContext,
    handleSetImageFromContext,
    handleRestartFromContext,
  } = useResourceDetail();
  const openWorkloadLogsTab = useOpenWorkloadLogsTab();
  const [sortKey, setSortKey] = useState<string | null>("created_at");
  const [sortDirection, setSortDirection] = useState<SortDirection>("desc");
  const currentCluster = useClusterStore((s) => s.currentCluster);
  const addFavorite = useFavoritesStore((s) => s.addFavorite);
  const removeFavorite = useFavoritesStore((s) => s.removeFavorite);
  const isFavorite = useFavoritesStore((s) => s.isFavorite);
  const clusterContext = currentCluster?.context || "";

  // Refresh when a resource is deleted from detail panel
  useRefreshOnDelete(refresh);

  const getDeploymentContextMenu = (dep: DeploymentInfo): ContextMenuItemDef[] => {
    const isFav = isFavorite(clusterContext, "deployments", dep.name, dep.namespace);
    return [
    {
      label: t("common.viewDetails"),
      icon: <Eye className="size-4" />,
      onClick: () => openResourceDetail("deployment", dep.name, dep.namespace),
    },
    {
      label: t("logs.viewLogs"),
      icon: <FileText className="size-4" />,
      onClick: () => openWorkloadLogsTab("deployment", dep.name, dep.namespace),
    },
    {
      label: "Scale",
      icon: <Scale className="size-4" />,
      onClick: () => handleScaleFromContext(dep.name, dep.namespace, dep.replicas, refresh),
    },
    {
      label: t("workloads.setImage"),
      icon: <Box className="size-4" />,
      onClick: () => handleSetImageFromContext("deployment", dep.name, dep.namespace, refresh),
    },
    { separator: true, label: "", onClick: () => {} },
    {
      label: isFav ? "Remove from Favorites" : "Add to Favorites",
      icon: <Star className={cn("size-4", isFav && "fill-yellow-500 text-yellow-500")} />,
      onClick: () => {
        if (isFav) {
          const favs = useFavoritesStore.getState().favorites[clusterContext] || [];
          const fav = favs.find(f => f.resourceType === "deployments" && f.name === dep.name && f.namespace === dep.namespace);
          if (fav) removeFavorite(clusterContext, fav.id);
        } else {
          addFavorite(clusterContext, "deployments", dep.name, dep.namespace);
          toast.success("Added to favorites", { description: dep.name });
        }
      },
    },
    { separator: true, label: "", onClick: () => {} },
    {
      label: t("common.copyName"),
      icon: <Copy className="size-4" />,
      onClick: () => {
        navigator.clipboard.writeText(dep.name);
        toast.success(t("common.copiedToClipboard"), { description: dep.name });
      },
    },
    {
      label: t("workloads.restart"),
      icon: <RefreshCw className="size-4" />,
      onClick: () => handleRestartFromContext(dep.name, dep.namespace, refresh),
    },
    { separator: true, label: "", onClick: () => {} },
    {
      label: t("common.delete"),
      icon: <Trash2 className="size-4" />,
      onClick: () => handleDeleteFromContext("deployment", dep.name, dep.namespace, refresh),
      variant: "destructive",
    },
  ];
  };

  return (
    <ResourceList
      title={t("navigation.deployments")}
      data={data}
      columns={translateColumns(deploymentColumns, t)}
      isLoading={isLoading}
      error={error}
      onRefresh={refresh}
      onRetry={retry}
      getRowKey={(dep) => dep.uid}
      getRowNamespace={(dep) => dep.namespace}
      emptyMessage={t("empty.deployments")}
      contextMenuItems={getDeploymentContextMenu}
      onRowClick={(dep) => openResourceDetail("deployment", dep.name, dep.namespace)}
      onViewLogs={(dep) => openWorkloadLogsTab("deployment", dep.name, dep.namespace)}
      sortKey={sortKey}
      sortDirection={sortDirection}
      onSortChange={(key, dir) => { setSortKey(key); setSortDirection(dir); }}
    />
  );
}
