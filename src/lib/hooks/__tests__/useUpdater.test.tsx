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
    useUIStore.setState({ settings: defaultSettings });
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  });

  it("makes no startup or interval request when automatic checks are off", async () => {
    setAutoCheckUpdates(false);

    renderHook(() => useUpdater({ checkInterval: 60 * 60 * 1000 }));

    await advance(3_000);
    await advance(60 * 60 * 1000);

    expect(mockCheck).not.toHaveBeenCalled();
  });

  it("checks after the startup delay when automatic checks are on", async () => {
    setAutoCheckUpdates(true);

    renderHook(() => useUpdater());

    await advance(3_000);

    expect(mockCheck).toHaveBeenCalledTimes(1);
  });
});
