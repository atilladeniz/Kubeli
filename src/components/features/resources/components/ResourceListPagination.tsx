"use client";

import {
  ChevronLeft,
  ChevronRight,
  ChevronsLeft,
  ChevronsRight,
} from "lucide-react";
import { useTranslations } from "next-intl";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";

export const PAGE_SIZE_OPTIONS = [25, 50, 100, 250, 0] as const;

interface ResourceListPaginationProps {
  totalItems: number;
  page: number;
  pageSize: number; // 0 means "All"
  onPageChange: (page: number) => void;
  onPageSizeChange: (pageSize: number) => void;
}

/**
 * Build a compact page number list with `"ellipsis"` markers around the active
 * page (e.g. `[1, "ellipsis", 4, 5, 6, "ellipsis", 12]`).
 */
export function getVisiblePages(
  currentPage: number,
  totalPages: number
): Array<number | "ellipsis"> {
  if (totalPages <= 7) {
    return Array.from({ length: totalPages }, (_, i) => i + 1);
  }

  const pages: Array<number | "ellipsis"> = [1];
  const left = Math.max(2, currentPage - 1);
  const right = Math.min(totalPages - 1, currentPage + 1);

  if (left > 2) pages.push("ellipsis");
  for (let i = left; i <= right; i++) {
    pages.push(i);
  }
  if (right < totalPages - 1) pages.push("ellipsis");
  pages.push(totalPages);

  return pages;
}

export function ResourceListPagination({
  totalItems,
  page,
  pageSize,
  onPageChange,
  onPageSizeChange,
}: ResourceListPaginationProps) {
  const t = useTranslations();

  if (totalItems === 0) return null;

  const showAll = pageSize <= 0;
  const totalPages = showAll ? 1 : Math.max(1, Math.ceil(totalItems / pageSize));
  const currentPage = Math.min(Math.max(1, page), totalPages);
  const start = showAll ? 1 : (currentPage - 1) * pageSize + 1;
  const end = showAll ? totalItems : Math.min(totalItems, currentPage * pageSize);
  const visiblePages = getVisiblePages(currentPage, totalPages);

  return (
    <div
      data-testid="resource-list-pagination"
      className="flex flex-wrap items-center justify-between gap-2 border-t border-border bg-background/80 px-3 py-1.5 text-xs text-muted-foreground"
    >
      <div className="flex items-center gap-3">
        <span className="tabular-nums">
          {t("resourceList.showingRange", {
            start,
            end,
            total: totalItems,
          })}
        </span>
        <div className="flex items-center gap-1.5">
          <span className="hidden sm:inline">{t("resourceList.rowsPerPage")}</span>
          <Select
            value={String(pageSize)}
            onValueChange={(value) => onPageSizeChange(Number(value))}
          >
            <SelectTrigger
              size="sm"
              aria-label={t("resourceList.rowsPerPage")}
              className="h-7 w-[76px] text-xs"
            >
              <SelectValue />
            </SelectTrigger>
            <SelectContent align="start">
              {PAGE_SIZE_OPTIONS.map((size) => (
                <SelectItem key={size} value={String(size)} className="text-xs">
                  {size === 0 ? t("common.all") : size}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      </div>

      {!showAll && totalPages > 1 && (
        <div className="flex items-center gap-1">
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            className="size-7"
            onClick={() => onPageChange(1)}
            disabled={currentPage <= 1}
            aria-label={t("resourceList.firstPage")}
          >
            <ChevronsLeft className="size-3.5" />
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            className="size-7"
            onClick={() => onPageChange(currentPage - 1)}
            disabled={currentPage <= 1}
            aria-label={t("resourceList.previousPage")}
          >
            <ChevronLeft className="size-3.5" />
          </Button>

          <div className="hidden sm:flex items-center gap-0.5">
            {visiblePages.map((entry, idx) =>
              entry === "ellipsis" ? (
                <span
                  key={`ellipsis-${idx}`}
                  className="px-1.5 text-muted-foreground select-none"
                >
                  …
                </span>
              ) : (
                <Button
                  key={entry}
                  type="button"
                  variant={entry === currentPage ? "outline" : "ghost"}
                  size="sm"
                  className="h-7 min-w-7 px-2 text-xs tabular-nums"
                  onClick={() => onPageChange(entry)}
                  aria-current={entry === currentPage ? "page" : undefined}
                >
                  {entry}
                </Button>
              )
            )}
          </div>

          <span className="sm:hidden px-2 tabular-nums">
            {currentPage} / {totalPages}
          </span>

          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            className="size-7"
            onClick={() => onPageChange(currentPage + 1)}
            disabled={currentPage >= totalPages}
            aria-label={t("resourceList.nextPage")}
          >
            <ChevronRight className="size-3.5" />
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            className="size-7"
            onClick={() => onPageChange(totalPages)}
            disabled={currentPage >= totalPages}
            aria-label={t("resourceList.lastPage")}
          >
            <ChevronsRight className="size-3.5" />
          </Button>
        </div>
      )}
    </div>
  );
}
