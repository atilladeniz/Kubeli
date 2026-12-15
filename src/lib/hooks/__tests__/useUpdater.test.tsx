import { act, renderHook } from "@testing-library/react";
import { check } from "@tauri-apps/plugin-updater";
import { useUpdater } from "../useUpdater";
import { defaultSettings, useUIStore } from "../../stores/ui-store";
import { useUpdaterStore } from "../../stores/updater-store";

jest.mock("next-intl", () => ({
  useTranslations: () => (key: string) => key,
}));

jest.mock("@/lib/tauri/commands", () => ({
  restartApp: jest.fn(),
}));

const mockCheck = check as jest.Mock;

const setAutoCheckUpdates = (enabled: boolean) =>
  useUIStore.setState({
    settings: { ...defaultSettings, autoCheckUpdates: enabled },
  });

const setUpdatePreferences = (preferences: {
  autoCheckUpdates?: boolean;
  autoInstallUpdates?: boolean;
}) =>
  useUIStore.setState({
    settings: { ...defaultSettings, ...preferences },
  });

const advance = async (ms: number) => {
  await act(async () => {
    jest.advanceTimersByTime(ms);
  });
};

describe("useUpdater automatic update checks", () => {
  beforeEach(() => {
    jest.useFakeTimers();
    jest.clearAllMocks();
    useUpdaterStore.getState().reset();
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
    mockCheck.mockResolvedValue(null);
  });

  afterEach(() => {
    jest.useRealTimers();
    act(() => {
      useUIStore.setState({ settings: defaultSettings });
    });
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  });

  it("makes no startup or interval request when automatic checks are off", async () => {
    setAutoCheckUpdates(false);

    renderHook(() =>
      useUpdater({ autoCheck: true, checkInterval: 60 * 60 * 1000 }),
    );

    await advance(3_000);
    await advance(60 * 60 * 1000);

    expect(mockCheck).not.toHaveBeenCalled();
  });

  it("does not auto-check without the autoCheck option", async () => {
    setAutoCheckUpdates(true);

    renderHook(() => useUpdater({ checkInterval: 60 * 60 * 1000 }));
    await advance(3_000);
    await advance(60 * 60 * 1000);

    expect(mockCheck).not.toHaveBeenCalled();
  });

  it("checks after the startup delay when automatic checks are on", async () => {
    setAutoCheckUpdates(true);

    renderHook(() => useUpdater({ autoCheck: true }));

    await advance(3_000);

    expect(mockCheck).toHaveBeenCalledTimes(1);
  });

  it("runs hourly checks while enabled and stops them when disabled", async () => {
    setAutoCheckUpdates(true);
    renderHook(() =>
      useUpdater({ autoCheck: true, checkInterval: 60 * 60 * 1000 }),
    );

    await advance(3_000);
    expect(mockCheck).toHaveBeenCalledTimes(1);

    await advance(60 * 60 * 1000);
    expect(mockCheck).toHaveBeenCalledTimes(2);

    act(() => setAutoCheckUpdates(false));
    await advance(60 * 60 * 1000);
    expect(mockCheck).toHaveBeenCalledTimes(2);
  });

  it("checks after the delay when automatic checks are toggled during it", async () => {
    setAutoCheckUpdates(true);
    renderHook(() => useUpdater({ autoCheck: true }));

    await advance(1_000);
    act(() => setAutoCheckUpdates(false));
    act(() => setAutoCheckUpdates(true));

    await advance(3_000);

    expect(mockCheck).toHaveBeenCalledTimes(1);
  });

  it("installs when a manual check is still pending at the startup deadline", async () => {
    setUpdatePreferences({ autoCheckUpdates: true, autoInstallUpdates: true });
    let resolveCheck!: (value: unknown) => void;
    const pendingCheck = new Promise((resolve) => {
      resolveCheck = resolve;
    });
    mockCheck.mockReturnValue(pendingCheck);
    const found = {
      version: "9.9.9",
      downloadAndInstall: jest.fn().mockResolvedValue(undefined),
    };

    renderHook(() => useUpdater({ autoCheck: true }));
    const manual = renderHook(() => useUpdater());
    let manualCheck!: Promise<unknown>;
    act(() => {
      manualCheck = manual.result.current.checkForUpdates();
    });
    await advance(3_000);

    await act(async () => {
      resolveCheck(found);
      await pendingCheck;
      await manualCheck;
    });
    await advance(0);

    expect(mockCheck).toHaveBeenCalledTimes(1);
    expect(found.downloadAndInstall).toHaveBeenCalledTimes(1);
  });

  it("does not auto-install after checks are disabled then re-enabled", async () => {
    setUpdatePreferences({ autoCheckUpdates: true, autoInstallUpdates: true });
    let resolveCheck!: (value: unknown) => void;
    const pendingCheck = new Promise((resolve) => {
      resolveCheck = resolve;
    });
    mockCheck.mockReturnValue(pendingCheck);
    const found = {
      version: "9.9.9",
      downloadAndInstall: jest.fn().mockResolvedValue(undefined),
    };

    renderHook(() => useUpdater({ autoCheck: true }));
    await advance(1_000);
    act(() => setAutoCheckUpdates(false));
    await advance(10_000);
    act(() =>
      setUpdatePreferences({ autoCheckUpdates: true, autoInstallUpdates: true }),
    );
    await advance(3_000);

    await act(async () => {
      resolveCheck(found);
      await pendingCheck;
    });
    await advance(0);

    expect(mockCheck).toHaveBeenCalledTimes(1);
    expect(found.downloadAndInstall).not.toHaveBeenCalled();
  });

  it("does not auto-install when checks are enabled after a disabled launch", async () => {
    setUpdatePreferences({ autoCheckUpdates: false, autoInstallUpdates: true });
    let resolveCheck!: (value: unknown) => void;
    const pendingCheck = new Promise((resolve) => {
      resolveCheck = resolve;
    });
    mockCheck.mockReturnValue(pendingCheck);
    const found = {
      version: "9.9.9",
      downloadAndInstall: jest.fn().mockResolvedValue(undefined),
    };

    renderHook(() => useUpdater({ autoCheck: true }));
    await advance(3_000);
    act(() =>
      setUpdatePreferences({ autoCheckUpdates: true, autoInstallUpdates: true }),
    );
    await advance(3_000);

    await act(async () => {
      resolveCheck(found);
      await pendingCheck;
    });
    await advance(0);

    expect(mockCheck).toHaveBeenCalledTimes(1);
    expect(found.downloadAndInstall).not.toHaveBeenCalled();
  });

  it("does not install when auto-install is disabled while the check is in flight", async () => {
    setUpdatePreferences({ autoCheckUpdates: true, autoInstallUpdates: true });
    let resolveCheck!: (value: unknown) => void;
    const pendingCheck = new Promise((resolve) => {
      resolveCheck = resolve;
    });
    mockCheck.mockReturnValue(pendingCheck);
    const found = {
      version: "9.9.9",
      downloadAndInstall: jest.fn().mockResolvedValue(undefined),
    };

    renderHook(() => useUpdater({ autoCheck: true }));
    await advance(3_000);
    act(() => setUpdatePreferences({ autoInstallUpdates: false }));

    await act(async () => {
      resolveCheck(found);
      await pendingCheck;
    });
    await advance(0);

    expect(found.downloadAndInstall).not.toHaveBeenCalled();
  });

  it("installs when the hook unmounts while the check is in flight", async () => {
    setUpdatePreferences({ autoCheckUpdates: true, autoInstallUpdates: true });
    let resolveCheck!: (value: unknown) => void;
    const pendingCheck = new Promise((resolve) => {
      resolveCheck = resolve;
    });
    mockCheck.mockReturnValue(pendingCheck);
    const found = {
      version: "9.9.9",
      downloadAndInstall: jest.fn().mockResolvedValue(undefined),
    };

    const { unmount } = renderHook(() => useUpdater({ autoCheck: true }));
    await advance(3_000);
    unmount();

    await act(async () => {
      resolveCheck(found);
      await pendingCheck;
    });
    await advance(0);

    expect(found.downloadAndInstall).toHaveBeenCalledTimes(1);
  });

  it("installs the update found after the hook was created", async () => {
    setAutoCheckUpdates(false);
    useUpdaterStore.setState({ update: null });
    const { result } = renderHook(() => useUpdater());
    // The auto-check effect captures this callback before the check resolves.
    const install = result.current.downloadAndInstall;
    const found = {
      version: "9.9.9",
      downloadAndInstall: jest.fn().mockResolvedValue(undefined),
    };

    act(() => {
      useUpdaterStore.getState().setAvailable(true, found as never);
    });
    await act(async () => {
      await install();
    });

    expect(found.downloadAndInstall).toHaveBeenCalledTimes(1);
  });
});
