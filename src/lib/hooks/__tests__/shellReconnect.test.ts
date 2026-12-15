import { renderHook, act, waitFor } from "@testing-library/react";
import { listen } from "@tauri-apps/api/event";
import { useShell } from "../useShell";
import { useNodeShell } from "../useNodeShell";
import { shellSendInput } from "../../tauri/commands";
import type { ShellEvent } from "../../types";

jest.mock("@tauri-apps/api/event", () => ({
  listen: jest.fn(),
}));

jest.mock("../../tauri/commands", () => ({
  shellStart: jest.fn().mockResolvedValue(undefined),
  nodeShellStart: jest.fn().mockResolvedValue(undefined),
  nodeShellCleanup: jest.fn().mockResolvedValue(undefined),
  shellSendInput: jest.fn().mockResolvedValue(undefined),
  shellResize: jest.fn().mockResolvedValue(undefined),
  shellClose: jest.fn().mockResolvedValue(undefined),
  getPodContainers: jest.fn().mockResolvedValue(["app"]),
}));

type Handler = (event: { payload: ShellEvent }) => void;

// Minimal stand-in for the Tauri event bus: every listen() adds a handler and
// its unlisten removes exactly that handler, like the real one.
const listeners = new Map<string, Set<Handler>>();
const emit = (eventName: string, payload: ShellEvent) =>
  listeners.get(eventName)?.forEach((handler) => handler({ payload }));
const listenerCount = (eventName: string) => listeners.get(eventName)?.size ?? 0;

beforeEach(() => {
  jest.clearAllMocks();
  listeners.clear();
  (listen as jest.Mock).mockImplementation((eventName: string, handler: Handler) => {
    const set = listeners.get(eventName) ?? new Set<Handler>();
    set.add(handler);
    listeners.set(eventName, set);
    return Promise.resolve(() => set.delete(handler));
  });
});

// Regression for #590: the terminal tab passes its own id as the session id,
// so every reconnect listens on the same event name. A "Closed" event cleared
// the session id, which made connect() skip removing the old listener, and each
// reconnect doubled the output (including the echo of typed characters).
const cases = [
  {
    name: "useShell",
    render: (onOutput: (data: string) => void) =>
      renderHook(() => useShell("default", "my-pod", { onOutput }, "tab-1")),
  },
  {
    name: "useNodeShell",
    render: (onOutput: (data: string) => void) =>
      renderHook(() => useNodeShell("node-1", { onOutput }, "tab-1")),
  },
];

describe.each(cases)("$name reconnect", ({ render }) => {
  it("keeps one listener and sends input once after repeated reconnects", async () => {
    const onOutput = jest.fn();
    const { result } = render(onOutput);
    const eventName = "shell-tab-1";

    const connectAndStart = async () => {
      await act(async () => {
        await result.current.connect();
      });
      act(() => emit(eventName, { type: "Started", data: { session_id: "tab-1" } }));
      await waitFor(() => expect(result.current.isConnected).toBe(true));
    };

    await connectAndStart();
    for (let i = 0; i < 3; i++) {
      act(() => emit(eventName, { type: "Closed", data: { session_id: "tab-1", reason: null } }));
      expect(result.current.isConnected).toBe(false);
      await connectAndStart();
    }

    expect(listenerCount(eventName)).toBe(1);

    act(() => emit(eventName, { type: "Output", data: "a" }));
    expect(onOutput).toHaveBeenCalledTimes(1);
    expect(onOutput).toHaveBeenCalledWith("a");

    await act(async () => {
      await result.current.sendInput("a");
    });
    expect(shellSendInput).toHaveBeenCalledTimes(1);
    expect(shellSendInput).toHaveBeenCalledWith("tab-1", "a");
  });
});
