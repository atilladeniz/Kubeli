import { useRef, useState } from "react";
import { useTranslations } from "next-intl";
import { Check, ChevronsUpDown, RefreshCw, Route, Search, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Badge } from "@/components/ui/badge";
import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
} from "@/components/ui/command";
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover";
import { NamespaceColorDot } from "@/components/features/resources/components/NamespaceColorDot";
import { cn } from "@/lib/utils";

interface DiagramToolbarProps {
  namespaces: string[];
  selectedNamespaces: string[];
  onSelectNamespace: (namespace: string) => void;
  onRemoveNamespace: (namespace: string) => void;
  searchInput: string;
  onSearch: (value: string) => void;
  onRefresh: () => void;
  isLoading: boolean;
  isCalculating: boolean;
  nodeCount: number;
  edgeCount: number;
  tracedNodeName?: string | null;
  tracedCount?: number;
  onClearTrace?: () => void;
}

export function DiagramToolbar({
  namespaces,
  selectedNamespaces,
  onSelectNamespace,
  onRemoveNamespace,
  searchInput,
  onSearch,
  onRefresh,
  isLoading,
  isCalculating,
  nodeCount,
  edgeCount,
  tracedNodeName,
  tracedCount = 0,
  onClearTrace,
}: DiagramToolbarProps) {
  const t = useTranslations("diagram");
  const tCommon = useTranslations("common");
  const searchInputRef = useRef<HTMLInputElement>(null);
  const [nsOpen, setNsOpen] = useState(false);

  const primaryNs = selectedNamespaces[0] ?? "default";
  const addedNamespaces = selectedNamespaces.slice(1);

  return (
    <div className="flex flex-wrap items-center gap-2 p-2 border-b">
      {/* Primary Namespace Selector (defaults to "default") */}
      <Popover open={nsOpen} onOpenChange={setNsOpen}>
        <PopoverTrigger asChild>
          <Button
            variant="outline"
            role="combobox"
            aria-expanded={nsOpen}
            aria-label={t("selectNamespace")}
            className="h-9 min-w-[150px] max-w-[220px] justify-between gap-2 px-3 text-xs font-medium"
            disabled={namespaces.length === 0}
          >
            <span className="flex items-center gap-2 truncate">
              <NamespaceColorDot namespace={primaryNs} />
              <span className="truncate">{primaryNs}</span>
            </span>
            <ChevronsUpDown className="size-3.5 shrink-0 opacity-50" />
          </Button>
        </PopoverTrigger>
        <PopoverContent className="w-[220px] p-0" align="start">
          <Command>
            <CommandInput placeholder={t("searchNamespaces")} />
            <CommandList>
              <CommandEmpty>{t("noNamespacesFound")}</CommandEmpty>
              <CommandGroup>
                {namespaces.map((ns) => {
                  const isSelected = selectedNamespaces.includes(ns);
                  return (
                    <CommandItem
                      key={ns}
                      value={ns}
                      onSelect={() => {
                        onSelectNamespace(ns);
                        setNsOpen(false);
                      }}
                      className="flex items-center gap-2 text-xs"
                    >
                      <NamespaceColorDot namespace={ns} />
                      <span className="truncate flex-1">{ns}</span>
                      {isSelected && <Check className="size-3.5 shrink-0 text-primary" />}
                    </CommandItem>
                  );
                })}
              </CommandGroup>
            </CommandList>
          </Command>
        </PopoverContent>
      </Popover>

      {/* Added Cross-Namespaces (persistent until app restart or manual removal) */}
      {addedNamespaces.map((ns) => (
        <Badge
          key={ns}
          variant="secondary"
          className="h-7 gap-1.5 px-2 text-xs font-medium"
        >
          <NamespaceColorDot namespace={ns} />
          <span>+{ns}</span>
          <button
            type="button"
            onClick={() => onRemoveNamespace(ns)}
            className="rounded p-0.5 hover:bg-muted-foreground/20"
            aria-label={t("removeNamespace", { namespace: ns })}
          >
            <X className="size-3" />
          </button>
        </Badge>
      ))}

      {/* Search */}
      <div className="relative flex-1 min-w-[180px] max-w-xs">
        <Search className="absolute left-2.5 top-1/2 -translate-y-1/2 size-4 text-muted-foreground" />
        <Input
          ref={searchInputRef}
          placeholder={t("searchResources")}
          value={searchInput}
          onChange={(e) => onSearch(e.target.value)}
          className="pl-9 pr-8"
        />
        {searchInput.length > 0 && (
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            className="absolute right-1 top-1/2 size-6 -translate-y-1/2 rounded"
            onClick={() => {
              onSearch("");
              searchInputRef.current?.focus();
            }}
            aria-label={`${tCommon("clear")} ${tCommon("search")}`}
          >
            <X className="size-3.5" />
          </Button>
        )}
      </div>

      {/* Refresh */}
      <Button
        variant="outline"
        size="icon"
        onClick={onRefresh}
        disabled={isLoading || isCalculating}
        aria-label={tCommon("refresh")}
      >
        <RefreshCw
          className={cn(
            "size-4",
            (isLoading || isCalculating) && "animate-spin"
          )}
        />
      </Button>

      {/* Active Trace Badge */}
      {tracedNodeName && onClearTrace && (
        <div className="flex items-center gap-1.5 rounded-md border border-primary/30 bg-primary/10 px-2.5 py-1 text-xs text-primary">
          <Route className="size-3.5 shrink-0" />
          <span className="max-w-[180px] truncate font-medium">
            {t("tracing", { name: tracedNodeName, count: tracedCount })}
          </span>
          <button
            type="button"
            onClick={onClearTrace}
            className="rounded p-0.5 hover:bg-primary/20"
            aria-label={t("clearTrace")}
          >
            <X className="size-3" />
          </button>
        </div>
      )}

      <div className="flex items-center gap-1 ml-auto">
        <Badge variant="secondary" className="text-xs">
          {t("nodes", { count: nodeCount })}
        </Badge>
        <Badge variant="secondary" className="text-xs">
          {t("edges", { count: edgeCount })}
        </Badge>
      </div>
    </div>
  );
}
