import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { PROVIDER_PRESETS } from "../lib/api";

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

describe("SettingsView", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "list_themes") return { themes: [{ id: "default", name: "RustyHarness Default", version: "1.0.0", description: "", colors: { light: {}, dark: {} }, typography: {}, spacing: {}, radius: {}, components: {} }], warnings: [] };
      if (cmd === "get_settings") return settingsFixture;
      if (cmd === "set_compaction") return { ...settingsFixture.compaction, trigger_percent: 95, keep_last_turns: 1 };
      if (cmd === "fetch_models") {
        return [{ id: "qwen", context_window: 32768, capabilities: { context_window: 32768, max_output_tokens: 4096, supports_tools: true, supports_reasoning: true, supports_vision: false } }];
      }
      if (cmd === "test_connection") return { ok: true, detail: "Connected — 1 model(s) found", model_count: 1 };
      return undefined;
    });
  });

  it("lists providers with masked-key indicator and presets", async () => {
    render(<SettingsView onClose={vi.fn()} onSaved={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("LM Studio")).toBeInTheDocument());
    expect(screen.getByText("key saved")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "+ OpenAI" })).toBeInTheDocument();
    expect(PROVIDER_PRESETS).toHaveLength(6);
  });

  it("preset prefills base URL and fetch-models populates the picker", async () => {
    render(<SettingsView onClose={vi.fn()} onSaved={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("LM Studio")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("button", { name: "+ LM Studio" }));
    expect(screen.getByLabelText("Base URL")).toHaveValue("http://localhost:1234/v1");
    fireEvent.click(screen.getByRole("button", { name: "Fetch models" }));
    await waitFor(() => expect(screen.getByText(/1 model\(s\) fetched/)).toBeInTheDocument());
    expect(screen.getByRole("option", { name: /qwen/ })).toBeInTheDocument();
  });

  it("test connection shows success feedback", async () => {
    render(<SettingsView onClose={vi.fn()} onSaved={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("LM Studio")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("button", { name: "+ Ollama" }));
    fireEvent.click(screen.getByRole("button", { name: "Test connection" }));
    await waitFor(() => expect(screen.getByText(/Connected — 1 model/)).toBeInTheDocument());
  });

  it("compaction tab shows effective clamped values after save", async () => {
    render(<SettingsView onClose={vi.fn()} onSaved={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("LM Studio")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("tab", { name: "Compaction" }));
    expect(screen.getByLabelText(/Trigger threshold/)).toHaveValue(80);
    fireEvent.change(screen.getByLabelText(/Trigger threshold/), { target: { value: "200" } });
    fireEvent.click(screen.getByRole("button", { name: "Save compaction settings" }));
    await waitFor(() =>
      expect(screen.getByText(/Compaction saved \(trigger 95%, keep last 1\)/)).toBeInTheDocument(),
    );
  });

  it("general tab persists steer and thinking-card defaults", async () => {
    render(<SettingsView onClose={vi.fn()} onSaved={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("LM Studio")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("tab", { name: "General" }));
    fireEvent.change(screen.getByLabelText("Steer default"), { target: { value: "steer" } });
    fireEvent.click(screen.getByRole("button", { name: "Save general settings" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "set_settings",
        expect.objectContaining({ general: expect.objectContaining({ steer_default: "steer" }) }),
      ),
    );
  });
});

import { render as render2, screen as screen2, waitFor as waitFor2 } from "@testing-library/react";
import SettingsView2 from "./SettingsView";
import { fireEvent as fireEvent2 } from "@testing-library/react";

describe("General save confirmation", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "list_themes") return { themes: [{ id: "default", name: "RustyHarness Default", version: "1.0.0", description: "", colors: { light: {}, dark: {} }, typography: {}, spacing: {}, radius: {}, components: {} }], warnings: [] };
      if (cmd === "get_settings") return settingsFixture;
      return undefined;
    });
  });

  it("shows a confirmation after saving general settings", async () => {
    render(<SettingsView onClose={vi.fn()} onSaved={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("LM Studio")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("tab", { name: "General" }));
    fireEvent.click(screen.getByRole("button", { name: "Save general settings" }));
    await waitFor(() =>
      expect(screen.getByText("General settings saved")).toBeInTheDocument(),
    );
  });

  it("shows an error instead of a confirmation when the save rejects", async () => {
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "list_themes") return { themes: [{ id: "default", name: "RustyHarness Default", version: "1.0.0", description: "", colors: { light: {}, dark: {} }, typography: {}, spacing: {}, radius: {}, components: {} }], warnings: [] };
      if (cmd === "get_settings") return settingsFixture;
      if (cmd === "set_settings") throw new Error("missing required argument");
      return undefined;
    });
    render(<SettingsView onClose={vi.fn()} onSaved={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("LM Studio")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("tab", { name: "General" }));
    fireEvent.click(screen.getByRole("button", { name: "Save general settings" }));
    await waitFor(() =>
      expect(screen.getByText(/Saving general settings failed/)).toBeInTheDocument(),
    );
    expect(screen.queryByText("General settings saved")).not.toBeInTheDocument();
  });
});

describe("Model capability overrides", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "list_themes") return { themes: [{ id: "default", name: "RustyHarness Default", version: "1.0.0", description: "", colors: { light: {}, dark: {} }, typography: {}, spacing: {}, radius: {}, components: {} }], warnings: [] };
      if (cmd === "get_settings") return settingsFixture;
      if (cmd === "fetch_models") {
        return [{ id: "qwen", context_window: 32768, capabilities: { context_window: 32768, max_output_tokens: 4096, supports_tools: true, supports_reasoning: true, supports_vision: false } }];
      }
      return undefined;
    });
  });

  it("defaults context and max-output fields to the provider-reported values", async () => {
    render(<SettingsView onClose={vi.fn()} onSaved={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("LM Studio")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("button", { name: "+ LM Studio" }));
    fireEvent.click(screen.getByRole("button", { name: "Fetch models" }));
    await waitFor(() =>
      expect(screen.getByLabelText("qwen context_window override")).toHaveValue(32768),
    );
    expect(screen.getByLabelText("qwen max_output_tokens override")).toHaveValue(4096);
  });
});

describe("Extensions tab", () => {
  it("lists extensions and toggles enablement", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "list_themes") return { themes: [{ id: "default", name: "RustyHarness Default", version: "1.0.0", description: "", colors: { light: {}, dark: {} }, typography: {}, spacing: {}, radius: {}, components: {} }], warnings: [] };
      if (cmd === "get_settings") return settingsFixture;
      if (cmd === "list_extensions") {
        return {
          extensions: [
            { id: "demo", name: "Demo", version: "1.0.0", description: "Demo extension", enabled: true, tool_definitions: [{ name: "ext_tool", description: "", version: "1.0.0", side_effects: "read-only", args_schema: {} }] },
          ],
          warnings: ["invalid manifest at C:\\extensions\\bad: missing `id`"],
        };
      }
      return undefined;
    });
    render2(<SettingsView2 onClose={vi.fn()} onSaved={vi.fn()} />);
    await waitFor2(() => expect(screen2.getByText("LM Studio")).toBeInTheDocument());
    fireEvent2.click(screen2.getByRole("tab", { name: "Extensions" }));
    await waitFor2(() => expect(screen2.getByText("Demo")).toBeInTheDocument());
    expect(screen2.getByText(/invalid manifest/)).toBeInTheDocument();
    expect(screen2.getByText(/ext_tool/)).toBeInTheDocument();
    fireEvent2.click(screen2.getByRole("checkbox"));
    await waitFor2(() =>
      expect(invokeMock).toHaveBeenCalledWith("set_extension_enabled", { id: "demo", enabled: false }),
    );
  });
});

describe("MCP editing", () => {
  it("preserves a disabled server when saving edits", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "list_themes") return { themes: [], warnings: [] };
      if (cmd === "get_settings") return settingsFixture;
      if (cmd === "list_mcp_servers") {
        return [{
          id: "disabled",
          healthy: false,
          config: {
            transport: "stdio",
            command: "server-command",
            args: [],
            env: {},
            url: null,
            headers: {},
            enabled: false,
          },
        }];
      }
      return undefined;
    });
    render(<SettingsView onClose={vi.fn()} onSaved={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("LM Studio")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("tab", { name: "MCP" }));
    await waitFor(() => expect(screen.getByText("disabled")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("button", { name: "Edit" }));
    fireEvent.click(screen.getByRole("button", { name: "Save server" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "save_mcp_server",
        expect.objectContaining({
          id: "disabled",
          config: expect.objectContaining({ enabled: false }),
        }),
      ),
    );
  });
});

describe("General theme selection", () => {
  it("populates the theme dropdown from the startup scan", async () => {
    invokeMock.mockReset();
    invokeMock.mockImplementation(async (cmd: string) => {
      if (cmd === "list_themes") {
        return {
          themes: [
            { id: "default", name: "RustyHarness Default", version: "1.0.0", description: "", colors: { light: {}, dark: {} }, typography: {}, spacing: {}, radius: {}, components: {} },
            { id: "forest", name: "Forest", version: "2.1.0", description: "", colors: { light: {}, dark: {} }, typography: {}, spacing: {}, radius: {}, components: {} },
          ],
          warnings: [],
        };
      }
      if (cmd === "get_settings") return settingsFixture;
      return undefined;
    });
    render(<SettingsView onClose={vi.fn()} onSaved={vi.fn()} />);
    await waitFor(() => expect(screen.getByText("LM Studio")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("tab", { name: "General" }));
    expect(screen.getByRole("option", { name: /Forest \(v2.1.0\)/ })).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText("Theme"), { target: { value: "forest" } });
    fireEvent.click(screen.getByRole("button", { name: "Save general settings" }));
    await waitFor(() =>
      expect(invokeMock).toHaveBeenCalledWith(
        "set_settings",
        expect.objectContaining({ general: expect.objectContaining({ theme: "forest" }) }),
      ),
    );
  });
});
