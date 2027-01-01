import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import SettingsView from "./SettingsView";

const settingsFixture = {
  general: {
    default_provider: null,
    default_model: null,
    default_thinking: null,
    auto_approve_tools: false,
    context_size_cap: 0,
    thinking_card_default: "expanded",
    steer_default: "queue",
    checkpoint_retention: 0,
    output_truncation_cap: 0,
    secret_detection: true,
    theme: "default",
    theme_mode: "system",
    tokenizer: "auto",
    turn_cap: 25,
    verification_tools: [],
  },
  diagnostics: { auto_run: true, command: null, timeout_seconds: 120, include_warnings: false },
  compaction: {
    enabled: true,
    trigger_percent: 80,
    keep_last_turns: 4,
    max_summary_tokens: 2000,
    use_active_model: true,
    compaction_provider_id: null,
    compaction_model: null,
    preserve_open_tasks: true,
    preserve_files_changed: true,
    preserve_decisions: true,
    preserve_errors: true,
    preserve_pending_tool_results: true,
  },
  providers: [
    { id: "lmstudio", name: "LM Studio", base_url: "http://localhost:1234/v1", default_model: "qwen", has_key: true, headers: {} },
  ],
  model_overrides: {},
};

const theme = { id: "default", name: "Default", version: "1", description: "", colors: { light: {}, dark: {} }, typography: {}, spacing: {}, radius: {}, components: {} };

function baseInvoke(cmd: string) {
  if (cmd === "get_settings") return settingsFixture;
  if (cmd === "list_themes") return { themes: [theme], warnings: [] };
  if (cmd === "list_mcp_servers") return [{
    id: "server",
    healthy: true,
    config: { transport: "stdio", command: "server", args: [], env: {}, url: null, headers: {}, enabled: true },
  }];
  if (cmd === "fetch_models") return [{
    id: "qwen",
    context_window: 32768,
    capabilities: { context_window: 32768, max_output_tokens: 4096, supports_tools: true, supports_reasoning: true, supports_vision: false },
  }];
  return undefined;
}

describe("Settings regressions", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (cmd: string) => baseInvoke(cmd));
  });

  it("shows a retryable error when settings fail to load", async () => {
    let fail = true;
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "get_settings" && fail) throw new Error("offline");
      return baseInvoke(cmd);
    });
    render(<SettingsView onClose={vi.fn()} onSaved={vi.fn()} />);
    expect(await screen.findByText(/Could not load settings:.*offline/)).toBeInTheDocument();
    fail = false;
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(screen.getByText("LM Studio")).toBeInTheDocument());
  });

  it("focuses the loaded dialog and supports arrow-key tabs", async () => {
    render(<SettingsView onClose={vi.fn()} onSaved={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("LM Studio")).toBeInTheDocument());
    const dialog = screen.getByRole("dialog", { name: "Settings" });
    await waitFor(() => expect(dialog).toHaveFocus());
    const providers = screen.getByRole("tab", { name: "Providers" });
    providers.focus();
    fireEvent.keyDown(providers, { key: "ArrowRight" });
    const tools = screen.getByRole("tab", { name: "Tools" });
    expect(tools).toHaveAttribute("aria-selected", "true");
    expect(tools).toHaveFocus();
  });

  it("keeps null capability overrides on the probed option", async () => {
    render(<SettingsView onClose={vi.fn()} onSaved={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("LM Studio")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("button", { name: "+ LM Studio" }));
    fireEvent.click(screen.getByRole("button", { name: "Fetch models" }));
    const select = await screen.findByLabelText("qwen supports_reasoning override");
    expect(select).toHaveValue("");
    fireEvent.change(select, { target: { value: "no" } });
    expect(select).toHaveValue("no");
    fireEvent.change(select, { target: { value: "" } });
    expect(select).toHaveValue("");
  });

  it("shows MCP save failures instead of clearing the form", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "save_mcp_server") throw new Error("read only");
      return baseInvoke(cmd);
    });
    render(<SettingsView onClose={vi.fn()} onSaved={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("LM Studio")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("tab", { name: "MCP" }));
    await waitFor(() => expect(screen.getByText("server")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("button", { name: "Edit" }));
    fireEvent.click(screen.getByRole("button", { name: "Save server" }));
    expect(await screen.findByText(/Saving MCP server failed:.*read only/)).toBeInTheDocument();
    expect(screen.getByLabelText("Server ID")).toHaveValue("server");
  });
});
