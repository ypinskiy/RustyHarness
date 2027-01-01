import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ModelInfo, ProviderView } from "./lib/api";
import App from "./App";

const invokeMock = vi.fn();
const listenMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
  Channel: class {
    onmessage: ((event: unknown) => void) | null = null;
  },
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => listenMock(...args),
}));

const providers: ProviderView[] = [
  { id: "p1", name: "One", base_url: null, default_model: null, thinking_style: null, has_key: false, headers: {} },
  { id: "p2", name: "Two", base_url: null, default_model: null, thinking_style: null, has_key: false, headers: {} },
];

function model(id: string): ModelInfo {
  return {
    id,
    context_window: null,
    capabilities: {
      context_window: null,
      max_output_tokens: null,
      supports_tools: null,
      supports_reasoning: null,
      supports_vision: null,
    },
  };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function baseInvoke(cmd: string) {
  switch (cmd) {
    case "list_workspaces": return [];
    case "list_providers": return providers;
    case "get_settings": return null;
    case "list_themes": return { themes: [], warnings: [] };
    case "list_tools": return { tools: [], errors: [] };
    case "context_window": return null;
    case "list_models": return [];
    default: return undefined;
  }
}

function enableTauri(): void {
  Object.defineProperty(window, "__TAURI_INTERNALS__", { value: {}, configurable: true });
}

describe("App", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    listenMock.mockReset();
    listenMock.mockResolvedValue(() => {});
    delete (window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  });

  it("shows the browser fallback when Tauri internals are absent", async () => {
    render(<App />);
    expect(await screen.findByText(/Running in a browser/)).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "RustyHarness" })).toBeInTheDocument();
  });

  it("ignores an older provider model response after the provider changes", async () => {
    const first = deferred<ModelInfo[]>();
    const second = deferred<ModelInfo[]>();
    invokeMock.mockImplementation(async (cmd: string, args?: { providerId?: string }) => {
      if (cmd === "list_models") return args?.providerId === "p1" ? first.promise : second.promise;
      return baseInvoke(cmd);
    });
    enableTauri();
    render(<App />);
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("list_models", { providerId: "p1" }));
    fireEvent.change(screen.getByLabelText("Provider"), { target: { value: "p2" } });
    await waitFor(() => expect(invokeMock).toHaveBeenCalledWith("list_models", { providerId: "p2" }));
    await act(async () => {
      second.resolve([model("new-model")]);
      await second.promise;
    });
    await waitFor(() => expect(screen.getByLabelText("Model")).toHaveValue("new-model"));
    await act(async () => {
      first.resolve([model("old-model")]);
      await first.promise;
    });
    expect(screen.getByLabelText("Model")).toHaveValue("new-model");
    expect(screen.queryByRole("option", { name: "old-model" })).not.toBeInTheDocument();
  });
});
