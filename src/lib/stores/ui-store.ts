import { create } from "zustand";
import { persist, createJSONStorage } from "zustand/middleware";
import type { Locale } from "@/i18n/config";
import { defaultLocale, isValidLocale } from "@/i18n/config";
import type { AiCliProvider, AiModelChoice } from "../tauri/commands/ai";

export type Theme = "light" | "dark" | "classic-dark" | "system";

export type VibrancyLevel = "off" | "standard" | "more" | "extra";

export type PortForwardBrowserBehavior = "ask" | "always" | "never";
/** "reconnect": connect to the last cluster; "selector": show the cluster list */
export type StartupBehavior = "reconnect" | "selector";

export type ProxyType = "none" | "system" | "http" | "socks5";

// Single source of truth for the provider union lives in the Tauri bindings.
export type { AiCliProvider };

export type LogCloseConfirmation = "ask" | "never";

export interface AppSettings {
  // Appearance
  theme: Theme;
  vibrancyLevel: VibrancyLevel; // Window blur/transparency level (macOS)
  locale: Locale; // UI language, see i18n/config.ts

  // General
  defaultNamespace: string;
  refreshInterval: number; // in seconds
  /** Metrics polling interval in seconds; 0 disables automatic polling */
  metricsRefreshInterval: number;

  // Port Forward
  portForwardOpenBrowser: PortForwardBrowserBehavior;

  // Updates
  /** Automatic startup/hourly update checks; off means the manual check only. */
  autoCheckUpdates: boolean;
  autoInstallUpdates: boolean;

  // Logs
  logRetentionLines: number;
  logShowTimestamps: boolean;
  logCloseConfirmation: LogCloseConfirmation;

  // Editor
  editorFontSize: number;
  editorWordWrap: boolean;

  // Performance
  enableAnimations: boolean;
  virtualScrollThreshold: number;

  // Network/Proxy
  proxyType: ProxyType;
  proxyHost: string;
  proxyPort: number;
  proxyUsername: string;
  proxyPassword: string;

  // AI Assistant
  aiCliProvider: AiCliProvider;
  /** Model/effort per provider; unset = the CLI's own default */
  aiModelChoice: Partial<Record<AiCliProvider, AiModelChoice>>;

  // Home screen
  clusterViewLayout: "grid" | "list";
  /** What the home screen does on launch */
  startupBehavior: StartupBehavior;

  // Resource detail: metadata section folded away in the overview
  overviewMetadataCollapsed: boolean;
}

export const defaultSettings: AppSettings = {
  theme: "classic-dark",
  vibrancyLevel: "standard",
  locale: defaultLocale,
  defaultNamespace: "",
  refreshInterval: 30,
  // Matches the previous hardcoded cluster-overview cadence
  metricsRefreshInterval: 15,
  portForwardOpenBrowser: "ask",
  autoCheckUpdates: true,
  autoInstallUpdates: false,
  logRetentionLines: 5000,
  logShowTimestamps: true,
  logCloseConfirmation: "ask",
  editorFontSize: 13,
  editorWordWrap: false,
  enableAnimations: true,
  virtualScrollThreshold: 100,
  proxyType: "none",
  proxyHost: "",
  proxyPort: 8080,
  proxyUsername: "",
  proxyPassword: "",
  aiCliProvider: "claude",
  aiModelChoice: {},
  clusterViewLayout: "grid",
  startupBehavior: "reconnect",
  overviewMetadataCollapsed: false,
};

interface UIState {
  // Settings
  settings: AppSettings;

  // Computed theme (resolves "system" to actual theme)
  resolvedTheme: "light" | "dark" | "classic-dark";

  // Settings panel state
  isSettingsOpen: boolean;
  settingsInitialTab: string;

  // AI panel state
  isAIAssistantOpen: boolean;

  // Navigation state - for navigating to specific resources
  pendingPodLogs: { namespace: string; podName: string } | null;

  // Refresh trigger - incremented when a resource is deleted from detail panel
  // Views can watch this to know when to refresh
  resourceDeleteTrigger: number;

  // Keyboard shortcut triggers - incremented to signal actions to child components
  refreshTrigger: number;
  searchFocusTrigger: number;

  // Create resource panel state
  isCreateResourceOpen: boolean;
  // Pre-filled YAML for the create panel (e.g. Job generated from a CronJob);
  // consumed once by CreateResourcePanel on mount
  createResourceInitialYaml: string | null;

  // Actions
  setTheme: (theme: Theme) => void;
  setLocale: (locale: Locale) => void;
  updateSettings: (settings: Partial<AppSettings>) => void;
  resetSettings: () => void;
  setSettingsOpen: (open: boolean) => void;
  openSettingsTab: (tab: string) => void;
  setResolvedTheme: (theme: "light" | "dark" | "classic-dark") => void;
  setAIAssistantOpen: (open: boolean) => void;
  toggleAIAssistant: () => void;
  setPendingPodLogs: (
    pod: { namespace: string; podName: string } | null
  ) => void;
  triggerResourceDeleteRefresh: () => void;
  triggerRefresh: () => void;
  triggerSearchFocus: () => void;
  setCreateResourceOpen: (open: boolean) => void;
  /** Open the create panel pre-filled with the given YAML. */
  openCreateResourceWithYaml: (yaml: string) => void;
}

// Helper to get valid vibrancy level
const getValidVibrancyLevel = (value: unknown): VibrancyLevel => {
  const validLevels: VibrancyLevel[] = ["off", "standard", "more", "extra"];
  if (typeof value === "string" && validLevels.includes(value as VibrancyLevel)) {
    return value as VibrancyLevel;
  }
  return defaultSettings.vibrancyLevel;
};

export const useUIStore = create<UIState>()(
  persist(
    (set) => ({
      settings: defaultSettings,
      resolvedTheme: "classic-dark",
      isSettingsOpen: false,
      settingsInitialTab: "appearance",
      isAIAssistantOpen: false,
      pendingPodLogs: null,
      resourceDeleteTrigger: 0,
      refreshTrigger: 0,
      searchFocusTrigger: 0,
      isCreateResourceOpen: false,
      createResourceInitialYaml: null,

      setTheme: (theme) => {
        set((state) => ({
          settings: { ...state.settings, theme },
        }));

        // Update resolved theme
        let resolved: "light" | "dark" | "classic-dark";
        if (theme === "system") {
          const isDark =
            typeof window !== "undefined" &&
            window.matchMedia("(prefers-color-scheme: dark)").matches;
          resolved = isDark ? "dark" : "light";
        } else if (theme === "classic-dark") {
          resolved = "classic-dark";
        } else {
          resolved = theme as "light" | "dark";
        }
        set({ resolvedTheme: resolved });

        // Broadcast theme change to other windows (e.g. tray popup)
        import("@tauri-apps/api/event")
          .then(({ emit }) => emit("theme-changed", { theme, resolvedTheme: resolved }))
          .catch(() => {});
      },

      setLocale: (locale) =>
        set((state) => ({
          settings: { ...state.settings, locale },
        })),

      updateSettings: (newSettings) =>
        set((state) => ({
          settings: { ...state.settings, ...newSettings },
        })),

      resetSettings: () => {
        let resolvedTheme: "light" | "dark" | "classic-dark";
        if (defaultSettings.theme === "system") {
          resolvedTheme =
            typeof window !== "undefined" &&
            window.matchMedia("(prefers-color-scheme: dark)").matches
              ? "dark"
              : "light";
        } else if (defaultSettings.theme === "classic-dark") {
          resolvedTheme = "classic-dark";
        } else {
          resolvedTheme = defaultSettings.theme as "light" | "dark";
        }
        set({ settings: defaultSettings, resolvedTheme });
      },

      setSettingsOpen: (open) =>
        set({ isSettingsOpen: open, ...(!open && { settingsInitialTab: "appearance" }) }),

      openSettingsTab: (tab) =>
        set({ isSettingsOpen: true, settingsInitialTab: tab }),

      setResolvedTheme: (theme) => set({ resolvedTheme: theme }),

      setAIAssistantOpen: (open) => set({ isAIAssistantOpen: open }),

      toggleAIAssistant: () =>
        set((state) => ({ isAIAssistantOpen: !state.isAIAssistantOpen })),

      setPendingPodLogs: (pod) => set({ pendingPodLogs: pod }),

      triggerResourceDeleteRefresh: () =>
        set((state) => ({ resourceDeleteTrigger: state.resourceDeleteTrigger + 1 })),

      triggerRefresh: () =>
        set((state) => ({ refreshTrigger: state.refreshTrigger + 1 })),

      triggerSearchFocus: () =>
        set((state) => ({ searchFocusTrigger: state.searchFocusTrigger + 1 })),

      setCreateResourceOpen: (open) =>
        set({ isCreateResourceOpen: open, ...(!open && { createResourceInitialYaml: null }) }),

      openCreateResourceWithYaml: (yaml) =>
        set({ isCreateResourceOpen: true, createResourceInitialYaml: yaml }),
    }),
    {
      name: "kubeli-ui-settings",
      storage: createJSONStorage(() => localStorage),
      partialize: (state) => ({ settings: state.settings }),
      // Fill fields missing from older stores with defaults. This must run in
      // `merge`: persist hydrates synchronously while the store is still being
      // created, so a setState from onRehydrateStorage hit the not-yet-defined
      // useUIStore and was silently dropped, leaving new fields undefined.
      merge: (persisted, current) => {
        const persistedSettings = ((persisted as { settings?: Partial<AppSettings> } | undefined)
          ?.settings ?? {}) as Partial<AppSettings>;
        const settings: AppSettings = {
          ...defaultSettings,
          ...persistedSettings,
          vibrancyLevel: getValidVibrancyLevel(persistedSettings.vibrancyLevel),
          locale: isValidLocale(persistedSettings.locale as string)
            ? persistedSettings.locale!
            : defaultSettings.locale,
          clusterViewLayout: persistedSettings.clusterViewLayout === "list" ? "list" : "grid",
        };

        let resolvedTheme: "light" | "dark" | "classic-dark";
        if (settings.theme === "system") {
          const isDark =
            typeof window !== "undefined" &&
            window.matchMedia("(prefers-color-scheme: dark)").matches;
          resolvedTheme = isDark ? "dark" : "light";
        } else {
          resolvedTheme = settings.theme;
        }
        return { ...current, settings, resolvedTheme };
      },
    }
  )
);
