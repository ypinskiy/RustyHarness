import { useCallback, useEffect, useRef, useState } from "react";
import { applyTheme } from "../lib/theme";
import {
  deleteMcpServer,
  deleteProvider,
  duplicateProvider,
  fetchModels,
  getSettings,
  listExtensions,
  listThemes,
  listSkills,
  listMcpServers,
  listTools,
  openToolsFolder,
  restoreBuiltinTool,
  saveMcpServer,
  saveModelOverride,
  saveProvider,
  setApiKey,
  setCompaction,
  setDiagnostics,
  setExtensionEnabled,
  setSkillEnabled,
  setMcpEnabled,
  setSettings,
  setToolEnabled,
  setWorkspaceToolPolicy,
  testConnection,
  type CompactionSettings,
  type DiagnosticsSettings,
  type GeneralSettings,
  type McpServerView,
  type ModelInfo,
  type ProviderInput,
  type ProviderView,
  type SettingsView,
  type ToolView,
  PROVIDER_PRESETS,
} from "../lib/api";


type Tab = "providers" | "tools" | "skills" | "compaction" | "mcp" | "extensions" | "diagnostics" | "general";

function parseKeyValues(text: string): Record<string, string> {
  return Object.fromEntries(
    text
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter((line) => line && !line.startsWith("#"))
      .map((line) => {
        const separator = line.indexOf("=");
        return separator < 0
          ? [line, ""]
          : [line.slice(0, separator).trim(), line.slice(separator + 1).trim()];
      })
      .filter(([key]) => Boolean(key)),
  );
}

function keyValuesText(values: Record<string, string>): string {
  return Object.entries(values)
    .map(([key, value]) => `${key}=${value}`)
    .join("\n");
}

interface SettingsViewProps {
  onClose: () => void;
  onSaved: () => void;
  workspaceId?: string | null;
}

const TABS: [Tab, string][] = [
  ["providers", "Providers"],
  ["tools", "Tools"],
  ["skills", "Skills"],
  ["compaction", "Compaction"],
  ["mcp", "MCP"],
  ["extensions", "Extensions"],
  ["diagnostics", "Diagnostics"],
  ["general", "General"],
];

export default function SettingsView({ onClose, onSaved, workspaceId }: SettingsViewProps) {
  const [settings, setSettingsState] = useState<SettingsView | null>(null);
  const [themes, setThemes] = useState<import("../lib/api").Theme[]>([]);
  const [themeWarnings, setThemeWarnings] = useState<string[]>([]);
  const [tab, setTab] = useState<Tab>("providers");
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");
  const [loadError, setLoadError] = useState<string | null>(null);
  const [loadAttempt, setLoadAttempt] = useState(0);
  const dialogRef = useRef<HTMLDivElement>(null);
  const tabRefs = useRef<Partial<Record<Tab, HTMLButtonElement | null>>>({});
  const onCloseRef = useRef(onClose);
  const modalVisible = settings !== null || loadError !== null;

  useEffect(() => {
    onCloseRef.current = onClose;
  }, [onClose]);

  useEffect(() => {
    let active = true;
    setSettingsState(null);
    setLoadError(null);
    void getSettings()
      .then((loaded) => {
        if (active) setSettingsState(loaded);
      })
      .catch((reason) => {
        if (active) setLoadError(String(reason));
      });
    void listThemes()
      .then((view) => {
        if (!active) return;
        setThemes(view.themes);
        setThemeWarnings(view.warnings);
      })
      .catch((reason) => {
        if (active) setThemeWarnings([`Could not load themes: ${String(reason)}`]);
      });
    return () => {
      active = false;
    };
  }, [loadAttempt]);

  useEffect(() => {
    if (!modalVisible) return;
    const dialog = dialogRef.current;
    const previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    dialog?.focus();
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        onCloseRef.current();
        return;
      }
      if (event.key !== "Tab" || !dialog) return;
      const focusable = Array.from(dialog.querySelectorAll<HTMLElement>(
        'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
      )).filter((element) => element.tabIndex !== -1);
      if (focusable.length === 0) {
        event.preventDefault();
        dialog.focus();
        return;
      }
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      if (event.shiftKey && (document.activeElement === first || !dialog.contains(document.activeElement))) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && (document.activeElement === last || !dialog.contains(document.activeElement))) {
        event.preventDefault();
        first.focus();
      }
    };
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("keydown", onKeyDown);
      previousFocus?.focus();
    };
  }, [modalVisible]);

  const report = (message: string) => {
    setStatus(message);
    setError("");
    onSaved();
  };
  const reportError = (message: string) => {
    setError(message);
    setStatus("");
  };
  const refreshSettings = () => {
    void getSettings()
      .then(setSettingsState)
      .catch((reason) => reportError(`Could not refresh settings: ${String(reason)}`));
  };

  if (!settings) {
    return (
      <div ref={dialogRef} role="dialog" aria-modal="true" aria-label="Settings" tabIndex={-1} className="p-4">
        {loadError ? (
          <>
            <p role="alert" className="text-sm text-danger">Could not load settings: {loadError}</p>
            <div className="mt-3 flex gap-2">
              <button type="button" onClick={() => setLoadAttempt((attempt) => attempt + 1)} className="rounded border border-line px-3 py-1 text-sm">
                Retry
              </button>
              <button type="button" onClick={onClose} className="rounded border border-line px-3 py-1 text-sm">
                Close
              </button>
            </div>
          </>
        ) : (
          <p role="status" className="text-sm">Loading settings…</p>
        )}
      </div>
    );
  }

  const onTabKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    const current = TABS.findIndex(([id]) => id === tab);
    let next = current;
    if (event.key === "ArrowRight") next = (current + 1) % TABS.length;
    else if (event.key === "ArrowLeft") next = (current - 1 + TABS.length) % TABS.length;
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = TABS.length - 1;
    else return;
    event.preventDefault();
    const nextTab = TABS[next][0];
    setTab(nextTab);
    tabRefs.current[nextTab]?.focus();
  };

  const renderTab = (id: Tab) => {
    switch (id) {
      case "providers":
        return <ProvidersTab settings={settings} refresh={refreshSettings} report={report} reportError={reportError} />;
      case "tools":
        return <ToolsTab workspaceId={workspaceId} />;
      case "skills":
        return <SkillsTab workspaceId={workspaceId} />;
      case "compaction":
        return <CompactionTab settings={settings} refresh={refreshSettings} report={report} reportError={reportError} />;
      case "mcp":
        return <McpTab report={report} reportError={reportError} />;
      case "extensions":
        return <ExtensionsTab />;
      case "diagnostics":
        return <DiagnosticsTab settings={settings} refresh={refreshSettings} report={report} reportError={reportError} />;
      case "general":
        return <GeneralTab settings={settings} themes={themes} themeWarnings={themeWarnings} refresh={refreshSettings} report={report} reportError={reportError} />;
    }
  };

  return (
    <div
      ref={dialogRef}
      role="dialog"
      aria-modal="true"
      aria-labelledby="settings-title"
      tabIndex={-1}
      className="min-h-0 flex-1 overflow-auto p-4"
    >
      <div className="mb-3 flex items-center">
        <h1 id="settings-title" className="text-lg font-semibold">Settings</h1>
        <button
          type="button"
          onClick={onClose}
          className="ml-auto rounded border border-line px-2 py-1 text-sm"
        >
          Close
        </button>
      </div>
      <div className="mb-4 flex flex-wrap gap-1" role="tablist" aria-label="Settings sections" onKeyDown={onTabKeyDown}>
        {TABS.map(([id, label]) => (
          <button
            key={id}
            ref={(element) => { tabRefs.current[id] = element; }}
            id={`settings-tab-${id}`}
            type="button"
            role="tab"
            aria-selected={tab === id}
            aria-controls={`settings-panel-${id}`}
            tabIndex={tab === id ? 0 : -1}
            onClick={() => setTab(id)}
            className={`rounded px-3 py-1 text-sm ${
              tab === id ? "bg-accent text-on-accent" : "border border-line"
            }`}
          >
            {label}
          </button>
        ))}
      </div>
      {status && <p role="status" className="mb-3 text-sm text-success">{status}</p>}
      {error && <p role="alert" className="mb-3 text-sm text-danger">{error}</p>}
      {TABS.map(([id]) => (
        <div
          key={id}
          id={`settings-panel-${id}`}
          role="tabpanel"
          aria-labelledby={`settings-tab-${id}`}
          tabIndex={0}
          hidden={tab !== id}
        >
          {tab === id ? renderTab(id) : null}
        </div>
      ))}
    </div>
  );
}

function ProvidersTab({
  settings,
  refresh,
  report,
  reportError,
}: {
  settings: SettingsView;
  refresh: () => void;
  report: (message: string) => void;
  reportError: (message: string) => void;
}) {
  const [editing, setEditing] = useState<ProviderView | null>(null);
  const [form, setForm] = useState<ProviderInput>({
    id: "",
    name: "",
    base_url: null,
    default_model: null,
    headers: {},
  });
  const [apiKey, setApiKeyValue] = useState("");
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [testResult, setTestResult] = useState("");
  const [selectedModel, setSelectedModel] = useState("");

  const startNew = (preset?: { name: string; baseUrl: string }) => {
    setEditing(null);
    setForm({
      id: preset ? preset.name.toLowerCase().replace(/\s+/g, "-") : "",
      name: preset?.name ?? "",
      base_url: preset?.baseUrl ?? null,
      default_model: null,
      headers: {},
    });
    setApiKeyValue("");
    setModels([]);
    setTestResult("");
  };

  const startEdit = (provider: ProviderView) => {
    setEditing(provider);
    setForm({
      id: provider.id,
      name: provider.name,
      base_url: provider.base_url,
      default_model: provider.default_model,
      thinking_style: provider.thinking_style,
      headers: provider.headers ?? {},
    });
    setApiKeyValue("");
    setModels([]);
    setTestResult("");
  };

  const doFetchModels = async () => {
    try {
      const found = await fetchModels(form, apiKey.trim() || undefined);
      setModels(found);
      setTestResult(`${found.length} model(s) fetched`);
    } catch (err) {
      setTestResult(`Fetch failed: ${String(err)}`);
    }
  };

  const doTest = async () => {
    try {
      const result = await testConnection(form, apiKey.trim() || undefined);
      setTestResult(result.ok ? result.detail : `Connection failed: ${result.detail}`);
    } catch (err) {
      setTestResult(`Connection failed: ${String(err)}`);
    }
  };

  const doSave = async () => {
    try {
      await saveProvider(form);
      if (apiKey.trim()) {
        await setApiKey(form.id, apiKey.trim());
      }
    } catch (err) {
      reportError(`Saving provider failed: ${String(err)}`);
      return;
    }
    setEditing(null);
    setForm({ id: "", name: "", base_url: null, default_model: null, headers: {} });
    setApiKeyValue("");
    refresh();
    report("Provider saved");
  };

  return (
    <div>
      <div className="mb-3 flex flex-wrap gap-1" aria-label="Provider presets">
        {PROVIDER_PRESETS.map((preset) => (
          <button
            key={preset.name}
            type="button"
            onClick={() => startNew(preset)}
            className="rounded border border-line px-2 py-1 text-xs border-line"
          >
            + {preset.name}
          </button>
        ))}
        <button
          type="button"
          onClick={() => startNew()}
          className="rounded border border-line px-2 py-1 text-xs border-line"
        >
          + Custom
        </button>
      </div>
      <ul>
        {settings.providers.map((provider) => (
          <li key={provider.id} className="mb-2 flex items-center gap-2 rounded border border-line px-3 py-2 border-line">
            <div>
              <span className="font-semibold">{provider.name}</span>{" "}
              <span className="font-mono text-xs text-muted">{provider.base_url}</span>
              {provider.default_model && (
                <span className="text-xs text-muted"> · default: {provider.default_model}</span>
              )}
              {provider.has_key && <span className="ml-2 rounded bg-success-bg px-1 text-xs bg-success-bg">key saved</span>}
            </div>
            <div className="ml-auto flex gap-1">
              <button type="button" onClick={() => startEdit(provider)} className="rounded border px-2 py-0.5 text-xs border-line">
                Edit
              </button>
              <button
                type="button"
                onClick={() => {
                  void duplicateProvider(provider.id)
                    .then(() => { refresh(); report("Provider duplicated"); })
                    .catch((err) => reportError(`Duplicating provider failed: ${String(err)}`));
                }}
                className="rounded border px-2 py-0.5 text-xs"
              >
                Duplicate
              </button>
              <button
                type="button"
                onClick={() => {
                  if (!window.confirm(`Delete provider “${provider.name}”? This cannot be undone.`)) return;
                  void deleteProvider(provider.id)
                    .then(() => { refresh(); report("Provider deleted"); })
                    .catch((err) => reportError(`Deleting provider failed: ${String(err)}`));
                }}
                className="rounded border px-2 py-0.5 text-xs text-danger"
              >
                Delete
              </button>
            </div>
          </li>
        ))}
      </ul>
      {form.id || editing ? (
        <form
          aria-label="Provider form"
          className="mt-4 space-y-2 rounded border border-line p-3 border-line"
          onSubmit={(event) => { event.preventDefault(); void doSave(); }}
        >
          <label className="block text-sm">Name
            <input value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} className="mt-1 block w-full rounded border px-2 py-1 border-line bg-surface-1" />
          </label>
          <label className="block text-sm">ID
            <input value={form.id} disabled={Boolean(editing)} onChange={(e) => setForm({ ...form, id: e.target.value })} className="mt-1 block w-full rounded border px-2 py-1 border-line bg-surface-1" />
          </label>
          <label className="block text-sm">Base URL
            <input value={form.base_url ?? ""} onChange={(e) => setForm({ ...form, base_url: e.target.value || null })} className="mt-1 block w-full rounded border px-2 py-1 border-line bg-surface-1" />
          </label>
          <label className="block text-sm">Thinking dialect (auto from base URL)
            <select value={form.thinking_style ?? ""} onChange={(e) => setForm({ ...form, thinking_style: e.target.value || null })} className="mt-1 block w-full rounded border px-2 py-1 border-line bg-surface-1">
              <option value="">(auto)</option>
              <option value="ollama">Ollama</option>
              <option value="openai">OpenAI</option>
              <option value="openrouter">OpenRouter</option>
              <option value="lm-studio">LM Studio</option>
              <option value="vllm">vLLM</option>
              <option value="localai">LocalAI</option>
              <option value="chat-template-kwargs">Chat template kwargs</option>
            </select>
          </label>
          <label className="block text-sm">API key {editing?.has_key && "(masked — leave blank to keep)"}
            <input type="password" autoComplete="off" value={apiKey} onChange={(e) => setApiKeyValue(e.target.value)} placeholder="••••••••" className="mt-1 block w-full rounded border px-2 py-1 border-line bg-surface-1" />
          </label>
          <label className="block text-sm">Custom headers (KEY=VALUE, one per line)
            <textarea
              value={keyValuesText(form.headers)}
              onChange={(e) => setForm({ ...form, headers: parseKeyValues(e.target.value) })}
              rows={3}
              className="mt-1 block w-full rounded border px-2 py-1 font-mono text-xs border-line bg-surface-1"
            />
          </label>
          <div className="flex gap-2">
            <button type="button" onClick={() => void doFetchModels()} className="rounded border px-3 py-1 text-sm border-line">
              Fetch models
            </button>
            <button type="button" onClick={() => void doTest()} className="rounded border px-3 py-1 text-sm border-line">
              Test connection
            </button>
          </div>
          {testResult && <p role="status" className="text-sm">{testResult}</p>}
          {models.length > 0 && (
            <label className="block text-sm">Fetched models (click to set as default)
              <select value={selectedModel} onChange={(e) => { setSelectedModel(e.target.value); setForm({ ...form, default_model: e.target.value || null }); }} className="mt-1 block w-full rounded border px-2 py-1 border-line bg-surface-1">
                <option value="">(none)</option>
                {models.map((model) => (
                  <option key={model.id} value={model.id}>
                    {model.id}
                    {model.context_window ? ` — ${model.context_window} context` : ""}
                    {model.capabilities.supports_reasoning ? " — reasoning" : ""}
                    {model.capabilities.supports_reasoning === false ? " — no reasoning" : ""}
                  </option>
                ))}
              </select>
            </label>
          )}
          {models.length > 0 && (
            <ModelOverrides form={form} settings={settings} models={models} onSaved={report} reportError={reportError} />
          )}
          <div className="flex gap-2">
            <button type="submit" className="rounded bg-accent px-3 py-1 text-sm text-on-accent">
              Save provider
            </button>
            <button type="button" onClick={() => { setForm({ id: "", name: "", base_url: null, default_model: null, headers: {} }); setEditing(null); }} className="rounded border px-3 py-1 text-sm border-line">
              Cancel
            </button>
          </div>
        </form>
      ) : (
        <p className="text-sm text-muted">Pick a preset or add a custom provider to edit one.</p>
      )}
    </div>
  );
}

function ModelOverrides({
  form,
  settings,
  models,
  onSaved,
  reportError,
}: {
  form: ProviderInput;
  settings: SettingsView;
  models: ModelInfo[];
  onSaved: (message: string) => void;
  reportError: (message: string) => void;
}) {
  type Overrides = Partial<import("../lib/api").ModelCapabilityOverrides>;
  // Seed the numeric fields from the provider-reported (probed)
  // values, falling back to any already-saved override. Saving
  // only persists values that differ from the probed ones, so an
  // untouched field never writes a redundant override.
  const seed = (model: ModelInfo): Overrides => {
    const saved = settings.model_overrides[`${form.id}:${model.id}`];
    return {
      context_window: saved?.context_window ?? model.context_window ?? null,
      max_output_tokens: saved?.max_output_tokens ?? model.capabilities.max_output_tokens ?? null,
      supports_tools: saved?.supports_tools ?? null,
      supports_reasoning: saved?.supports_reasoning ?? null,
      supports_vision: saved?.supports_vision ?? null,
    };
  };
  const seedAll = (): Record<string, Overrides> =>
    Object.fromEntries(models.map((model) => [model.id, seed(model)]));
  const [overrides, setOverrides] = useState<Record<string, Overrides>>(seedAll);
  // Reseed only when the fetched model set changes, not on every
  // settings refresh, so in-progress edits are not wiped.
  useEffect(() => setOverrides(seedAll()), [models, form.id]);
  const boolSelect = (
    modelId: string,
    field: "supports_tools" | "supports_reasoning" | "supports_vision",
    label: string,
  ) => (
    <label className="text-xs">
      {label}:
      <select
        aria-label={`${modelId} ${field} override`}
        value={overrides[modelId]?.[field] === null || overrides[modelId]?.[field] === undefined
          ? ""
          : overrides[modelId]?.[field] ? "yes" : "no"}
        onChange={(e) =>
          setOverrides({
            ...overrides,
            [modelId]: { ...overrides[modelId], [field]: e.target.value === "" ? null : e.target.value === "yes" },
          })
        }
        className="ml-1 rounded border px-1 border-line bg-surface-1"
      >
        <option value="">(probed)</option>
        <option value="yes">Yes</option>
        <option value="no">No</option>
      </select>
    </label>
  );
  const numberField = (modelId: string, field: "context_window" | "max_output_tokens", label: string) => (
    <label className="text-xs">
      {label}:
      <input
        type="number"
        min={1}
        aria-label={`${modelId} ${field} override`}
        value={overrides[modelId]?.[field] ?? ""}
        onChange={(e) =>
          setOverrides({
            ...overrides,
            [modelId]: {
              ...overrides[modelId],
              [field]: e.target.value === "" ? null : Number(e.target.value),
            },
          })
        }
        className="ml-1 w-24 rounded border px-1 border-line bg-surface-1"
      />
    </label>
  );
  return (
    <div className="rounded bg-surface-2 p-2">
      <h3 className="text-sm font-semibold">Capability overrides (win over probed values)</h3>
      {models.map((model) => (
        <div key={model.id} className="mt-2 flex flex-wrap items-center gap-2 text-sm">
          <span className="font-mono">{model.id}</span>
          <span className="text-xs text-muted">
            {model.capabilities.supports_reasoning === null
              ? "reasoning: unknown \u2192 no thinking sent"
              : model.capabilities.supports_reasoning
                ? "reasoning: yes"
                : "reasoning: no"}
          </span>
          <span className="ml-auto flex flex-wrap items-center gap-2">
            {numberField(model.id, "context_window", "Context")}
            {numberField(model.id, "max_output_tokens", "Max output")}
            {boolSelect(model.id, "supports_tools", "Tools")}
            {boolSelect(model.id, "supports_reasoning", "Reasoning")}
            {boolSelect(model.id, "supports_vision", "Vision")}
            <button
              type="button"
              onClick={() => {
                const current = overrides[model.id] ?? {};
                const contextWindow = current.context_window;
                const maxOutput = current.max_output_tokens;
                if ((contextWindow != null && contextWindow < 1) || (maxOutput != null && maxOutput < 1)) {
                  reportError("Capability overrides must be positive numbers or blank.");
                  return;
                }
                void saveModelOverride(`${form.id}:${model.id}`, {
                  context_window:
                    contextWindow !== undefined && contextWindow !== null && contextWindow !== model.context_window
                      ? contextWindow
                      : null,
                  max_output_tokens:
                    maxOutput !== undefined && maxOutput !== null && maxOutput !== model.capabilities.max_output_tokens
                      ? maxOutput
                      : null,
                  supports_tools: current.supports_tools ?? null,
                  supports_reasoning: current.supports_reasoning ?? null,
                  supports_vision: current.supports_vision ?? null,
                })
                  .then(() => onSaved(`Override saved for ${model.id}`))
                  .catch((err) => reportError(`Saving override failed: ${String(err)}`));
              }}
              className="rounded border px-2 py-0.5 text-xs border-line"
            >
              Save override
            </button>
          </span>
        </div>
      ))}
    </div>
  );
}

function ToolsTab({ workspaceId }: { workspaceId?: string | null }) {
  const [tools, setTools] = useState<ToolView[]>([]);
  const [errors, setErrors] = useState<string[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const requestRef = useRef(0);
  const reload = useCallback(() => {
    const request = ++requestRef.current;
    setLoading(true);
    setError(null);
    void listTools(workspaceId)
      .then((view) => {
        if (request !== requestRef.current) return;
        setTools(view.tools);
        setErrors(view.errors);
      })
      .catch((reason) => {
        if (request === requestRef.current) setError(String(reason));
      })
      .finally(() => {
        if (request === requestRef.current) setLoading(false);
      });
  }, [workspaceId]);
  useEffect(() => {
    reload();
    return () => {
      requestRef.current += 1;
    };
  }, [reload]);
  const updatePolicy = (
    tool: ToolView,
    field: "enabled" | "auto_approve",
    value: boolean | null,
  ) => {
    if (!workspaceId) return;
    const enabled = field === "enabled" ? value : tool.workspace_enabled ?? null;
    const autoApprove = field === "auto_approve" ? value : tool.workspace_auto_approve ?? null;
    void setWorkspaceToolPolicy(workspaceId, tool.name, enabled, autoApprove)
      .then(reload)
      .catch((reason) => setError(`Could not update ${tool.name}: ${String(reason)}`));
  };
  return (
    <div>
      <p className="mb-3 rounded border border-warning bg-warning-bg px-3 py-2 text-sm">
        Adding, editing, or removing tool folders requires a restart. Enable/disable takes effect immediately.
      </p>
      <button type="button" onClick={() => void openToolsFolder().catch((reason) => setError(String(reason)))} className="mb-3 rounded border px-3 py-1 text-sm">
        Open tools folder
      </button>
      {loading && <p role="status" className="text-sm text-muted">Loading tools…</p>}
      {error && <p role="alert" className="mb-2 text-sm text-danger">{error}</p>}
      {errors.map((item) => (
        <p key={item} role="alert" className="mb-2 text-sm text-danger">{item}</p>
      ))}
      {!loading && tools.length === 0 && !error && <p className="text-sm text-muted">No tools found.</p>}
      <ul className="virtualized-list">
        {tools.map((tool) => (
          <li key={tool.name} className="mb-2 flex flex-wrap items-center gap-2 rounded border border-line px-3 py-2">
            <div>
              <span className="font-semibold">{tool.name}</span>{" "}
              <span className="text-xs text-muted">v{tool.version}</span>
              {tool.builtin && <span className="ml-2 rounded bg-info-bg px-1 text-xs">builtin</span>}
              <div className="text-xs text-muted">{tool.description}</div>
            </div>
            <label className="ml-auto flex items-center gap-1 text-sm">
              <input
                type="checkbox"
                checked={tool.enabled}
                onChange={(e) => {
                  const enabled = e.target.checked;
                  void setToolEnabled(tool.name, enabled)
                    .then(() => setTools((current) => current.map((item) => item.name === tool.name ? { ...item, enabled } : item)))
                    .catch((reason) => setError(`Could not update ${tool.name}: ${String(reason)}`));
                }}
              />
              Enabled
            </label>
            <label className="flex items-center gap-1 text-xs">
              Workspace
              <select
                aria-label={`${tool.name} workspace enabled`}
                disabled={!workspaceId}
                value={tool.workspace_enabled == null ? "inherit" : String(tool.workspace_enabled)}
                onChange={(e) => updatePolicy(tool, "enabled", e.target.value === "inherit" ? null : e.target.value === "true")}
                className="rounded border px-1 py-0.5 bg-surface-1"
              >
                <option value="inherit">Inherit</option>
                <option value="true">Enabled</option>
                <option value="false">Disabled</option>
              </select>
            </label>
            <label className="flex items-center gap-1 text-xs">
              Approval
              <select
                aria-label={`${tool.name} workspace approval`}
                disabled={!workspaceId}
                value={tool.workspace_auto_approve == null ? "inherit" : String(tool.workspace_auto_approve)}
                onChange={(e) => updatePolicy(tool, "auto_approve", e.target.value === "inherit" ? null : e.target.value === "true")}
                className="rounded border px-1 py-0.5 bg-surface-1"
              >
                <option value="inherit">Inherit</option>
                <option value="true">Auto-approve</option>
                <option value="false">Ask</option>
              </select>
            </label>
            {tool.missing && (
              <button
                type="button"
                onClick={() => void restoreBuiltinTool(tool.name).then(reload).catch((reason) => setError(String(reason)))}
                className="rounded border px-2 py-0.5 text-xs"
              >
                Restore built-in
              </button>
            )}
          </li>
        ))}
      </ul>
    </div>
  );
}

function CompactionTab({
  settings,
  refresh,
  report,
  reportError,
}: {
  settings: SettingsView;
  refresh: () => void;
  report: (message: string) => void;
  reportError: (message: string) => void;
}) {
  const [form, setForm] = useState<CompactionSettings>(settings.compaction);
  useEffect(() => setForm(settings.compaction), [settings]);
  const save = async () => {
    if (
      !Number.isFinite(form.trigger_percent) ||
      !Number.isFinite(form.keep_last_turns) ||
      !Number.isFinite(form.max_summary_tokens)
    ) {
      reportError("Compaction values must be valid numbers.");
      return;
    }
    try {
      const effective = await setCompaction(form);
      setForm(effective);
      refresh();
      report(`Compaction saved (trigger ${effective.trigger_percent}%, keep last ${effective.keep_last_turns})`);
    } catch (err) {
      reportError(`Saving compaction settings failed: ${String(err)}`);
    }
  };
  const numberField = (label: string, key: keyof CompactionSettings, min: number, max: number) => (
    <label className="block text-sm">
      {label}
      <input
        type="number"
        min={min}
        max={max}
        required
        value={String(form[key])}
        onChange={(e) => {
          if (e.target.value === "") return;
          const value = Number(e.target.value);
          if (Number.isFinite(value)) setForm({ ...form, [key]: value });
        }}
        className="mt-1 block w-full rounded border px-2 py-1 border-line bg-surface-1"
      />
    </label>
  );
  const toggle = (label: string, key: keyof CompactionSettings) => (
    <label className="flex items-center gap-2 text-sm">
      <input type="checkbox" checked={Boolean(form[key])} onChange={(e) => setForm({ ...form, [key]: e.target.checked })} />
      {label}
    </label>
  );
  return (
    <div className="space-y-3">
      {toggle("Enabled", "enabled")}
      {numberField("Trigger threshold (%)", "trigger_percent", 50, 95)}
      {numberField("Keep last N turns", "keep_last_turns", 1, 20)}
      {numberField("Max summary tokens", "max_summary_tokens", 1, 100000)}
      {toggle("Use active model for compaction", "use_active_model")}
      {!form.use_active_model && (
        <>
          <label className="block text-sm">Compaction provider ID
            <input value={form.compaction_provider_id ?? ""} onChange={(e) => setForm({ ...form, compaction_provider_id: e.target.value || null })} className="mt-1 block w-full rounded border px-2 py-1 border-line bg-surface-1" />
          </label>
          <label className="block text-sm">Compaction model
            <input value={form.compaction_model ?? ""} onChange={(e) => setForm({ ...form, compaction_model: e.target.value || null })} className="mt-1 block w-full rounded border px-2 py-1 border-line bg-surface-1" />
          </label>
        </>
      )}
      <fieldset>
        <legend className="text-sm font-semibold">Preserve in summary</legend>
        {toggle("Open tasks", "preserve_open_tasks")}
        {toggle("Files changed", "preserve_files_changed")}
        {toggle("Decisions", "preserve_decisions")}
        {toggle("Errors", "preserve_errors")}
        {toggle("Pending tool results", "preserve_pending_tool_results")}
      </fieldset>
      <button type="button" onClick={() => void save()} className="rounded bg-accent px-3 py-1 text-sm text-on-accent">
        Save compaction settings
      </button>
    </div>
  );
}

function McpTab({ report, reportError }: { report: (message: string) => void; reportError: (message: string) => void }) {
  const [servers, setServers] = useState<McpServerView[]>([]);
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const requestRef = useRef(0);
  const [id, setId] = useState("");
  const [transport, setTransport] = useState<"stdio" | "http">("stdio");
  const [command, setCommand] = useState("");
  const [args, setArgs] = useState("");
  const [url, setUrl] = useState("");
  const [envText, setEnvText] = useState("");
  const [headersText, setHeadersText] = useState("");
  const [editing, setEditing] = useState(false);
  const [enabled, setEnabled] = useState(true);

  const reload = useCallback(() => {
    const request = ++requestRef.current;
    setLoading(true);
    setLoadError(null);
    void listMcpServers()
      .then((loaded) => {
        if (request === requestRef.current) setServers(loaded);
      })
      .catch((reason) => {
        if (request === requestRef.current) setLoadError(String(reason));
      })
      .finally(() => {
        if (request === requestRef.current) setLoading(false);
      });
  }, []);
  useEffect(() => {
    reload();
    return () => {
      requestRef.current += 1;
    };
  }, [reload]);

  const save = async () => {
    if (!id.trim() || (transport === "stdio" && !command.trim()) || (transport === "http" && !url.trim())) {
      reportError("Enter a server ID and the required command or URL.");
      return;
    }
    try {
      await saveMcpServer(id.trim(), {
        transport,
        command: transport === "stdio" ? command.trim() : null,
        args: transport === "stdio" ? args.split(/\s+/).filter(Boolean) : [],
        env: transport === "stdio" ? parseKeyValues(envText) : {},
        url: transport === "http" ? url.trim() : null,
        headers: transport === "http" ? parseKeyValues(headersText) : {},
        enabled,
      });
      setId("");
      setCommand("");
      setArgs("");
      setUrl("");
      setEnvText("");
      setHeadersText("");
      setEditing(false);
      setEnabled(true);
      reload();
      report("MCP server saved");
    } catch (err) {
      reportError(`Saving MCP server failed: ${String(err)}`);
    }
  };

  const remove = async (server: McpServerView) => {
    if (!window.confirm(`Delete MCP server “${server.id}”? This cannot be undone.`)) return;
    try {
      await deleteMcpServer(server.id);
      reload();
      report("MCP server deleted");
    } catch (err) {
      reportError(`Deleting MCP server failed: ${String(err)}`);
    }
  };

  const startEdit = (server: McpServerView) => {
    setEditing(true);
    setId(server.id);
    setTransport(server.config.transport);
    setCommand(server.config.command ?? "");
    setArgs(server.config.args.join(" "));
    setUrl(server.config.url ?? "");
    setEnvText(keyValuesText(server.config.env));
    setHeadersText(keyValuesText(server.config.headers));
    setEnabled(server.config.enabled);
  };

  return (
    <div>
      <p role="alert" className="mb-3 rounded border border-warning bg-warning-bg px-3 py-2 text-sm bg-warning-bg">
        MCP servers connect at launch — add, edit, or remove servers, then restart the app.
      </p>
      {loading && <p role="status" className="text-sm text-muted">Loading MCP servers…</p>}
      {loadError && <p role="alert" className="mb-2 text-sm text-danger">{loadError}</p>}
      {!loading && !loadError && servers.length === 0 && <p className="text-sm text-muted">No MCP servers configured.</p>}
      <ul className="virtualized-list">
        {servers.map((server) => (
          <li key={server.id} className="mb-2 flex items-center gap-2 rounded border border-line px-3 py-2 border-line">
            <div>
              <span className="font-semibold">{server.id}</span>{" "}
              <span className="text-xs text-muted">
                {server.config.transport} · {server.config.transport === "stdio" ? server.config.command : server.config.url}
              </span>
              <span className={`ml-2 rounded px-1 text-xs ${server.healthy ? "bg-success-bg" : "bg-danger-bg"}`}>
                {server.healthy ? "healthy" : "unhealthy"}
              </span>
            </div>
            <div className="ml-auto flex items-center gap-1">
              <label className="flex items-center gap-1 text-xs">
                <input
                  type="checkbox"
                  checked={server.config.enabled}
                  onChange={(e) => void setMcpEnabled(server.id, e.target.checked)
                    .then(reload)
                    .catch((err) => reportError(`Could not update MCP server: ${String(err)}`))}
                />
                Enabled
              </label>
              <button type="button" onClick={() => startEdit(server)} className="rounded border px-2 py-0.5 text-xs border-line">
                Edit
              </button>
              <button type="button" onClick={() => void remove(server)} className="rounded border px-2 py-0.5 text-xs text-danger">
                Delete
              </button>
            </div>
          </li>
        ))}
      </ul>
      <form aria-label="MCP server form" className="mt-4 space-y-2 rounded border border-line p-3 border-line" onSubmit={(e) => { e.preventDefault(); void save(); }}>
        <label className="block text-sm">Server ID
          <input value={id} onChange={(e) => setId(e.target.value)} required className="mt-1 block w-full rounded border px-2 py-1 border-line bg-surface-1" />
        </label>
        <label className="flex items-center gap-2 text-sm">
          <input type="checkbox" checked={enabled} onChange={(e) => setEnabled(e.target.checked)} />
          Enabled
        </label>
        <label className="block text-sm">Transport
          <select value={transport} onChange={(e) => setTransport(e.target.value as "stdio" | "http")} className="mt-1 block w-full rounded border px-2 py-1 border-line bg-surface-1">
            <option value="stdio">stdio (subprocess)</option>
            <option value="http">Streamable HTTP</option>
          </select>
        </label>
        {transport === "stdio" ? (
          <>
            <label className="block text-sm">Command
              <input value={command} onChange={(e) => setCommand(e.target.value)} className="mt-1 block w-full rounded border px-2 py-1 border-line bg-surface-1" />
            </label>
            <label className="block text-sm">Args (space-separated)
              <input value={args} onChange={(e) => setArgs(e.target.value)} className="mt-1 block w-full rounded border px-2 py-1 border-line bg-surface-1" />
            </label>
          </>
        ) : (
          <label className="block text-sm">URL
            <input value={url} onChange={(e) => setUrl(e.target.value)} className="mt-1 block w-full rounded border px-2 py-1 border-line bg-surface-1" />
          </label>
        )}
        {transport === "stdio" ? (
          <label className="block text-sm">Environment (KEY=VALUE, one per line)
            <textarea value={envText} onChange={(e) => setEnvText(e.target.value)} rows={3} className="mt-1 block w-full rounded border px-2 py-1 font-mono text-xs border-line bg-surface-1" />
          </label>
        ) : (
          <label className="block text-sm">Headers (KEY=VALUE, one per line)
            <textarea value={headersText} onChange={(e) => setHeadersText(e.target.value)} rows={3} className="mt-1 block w-full rounded border px-2 py-1 font-mono text-xs border-line bg-surface-1" />
          </label>
        )}
        <div className="flex gap-2">
          <button type="submit" className="rounded bg-accent px-3 py-1 text-sm text-on-accent">
            {editing ? "Save server" : "Add server"}
          </button>
          {editing && (
            <button type="button" onClick={() => { setEditing(false); setId(""); setCommand(""); setArgs(""); setUrl(""); setEnvText(""); setHeadersText(""); setEnabled(true); }} className="rounded border px-3 py-1 text-sm">
              Cancel
            </button>
          )}
        </div>
      </form>
    </div>
  );
}

function ExtensionsTab() {
  const [view, setView] = useState<{ extensions: import("../lib/api").ExtensionView[]; warnings: string[] }>({ extensions: [], warnings: [] });
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const requestRef = useRef(0);
  const reload = useCallback(() => {
    const request = ++requestRef.current;
    setLoading(true);
    setError(null);
    void listExtensions()
      .then((loaded) => {
        if (request === requestRef.current) setView(loaded);
      })
      .catch((reason) => {
        if (request === requestRef.current) setError(String(reason));
      })
      .finally(() => {
        if (request === requestRef.current) setLoading(false);
      });
  }, []);
  useEffect(() => {
    reload();
    return () => {
      requestRef.current += 1;
    };
  }, [reload]);
  return (
    <div>
      <p className="mb-3 text-sm text-muted">
        Global, declarative only — extensions contribute skills, context files, and tool definitions.
        They never execute code. Enable/disable applies to new turns immediately.
      </p>
      {loading && <p role="status" className="text-sm text-muted">Loading extensions…</p>}
      {error && <p role="alert" className="mb-2 text-sm text-danger">{error}</p>}
      {view.warnings.map((warning) => (
        <p key={warning} role="alert" className="mb-2 rounded border border-warning bg-warning-bg px-3 py-2 text-sm bg-warning-bg">
          {warning}
        </p>
      ))}
      {view.extensions.length === 0 && <p className="text-sm text-muted">No extensions installed.</p>}
      <ul>
        {view.extensions.map((extension) => (
          <li key={extension.id} className="mb-2 rounded border border-line px-3 py-2 border-line">
            <div className="flex items-center gap-2">
              <div>
                <span className="font-semibold">{extension.name}</span>{" "}
                <span className="font-mono text-xs text-muted">v{extension.version}</span>
                <div className="text-xs text-muted">{extension.description}</div>
              </div>
              <label className="ml-auto flex items-center gap-1 text-sm">
                <input
                  type="checkbox"
                  checked={extension.enabled}
                  onChange={(e) => void setExtensionEnabled(extension.id, e.target.checked)
                    .then(reload)
                    .catch((reason) => setError(`Could not update extension: ${String(reason)}`))}
                />
                Enabled
              </label>
            </div>
            {extension.tool_definitions.length > 0 && (
              <p className="mt-1 text-xs text-muted">
                Tool definitions (not executable): {extension.tool_definitions.map((tool) => tool.name).join(", ")}
              </p>
            )}
          </li>
        ))}
      </ul>
    </div>
  );
}

function SkillsTab({ workspaceId }: { workspaceId?: string | null }) {
  const [skills, setSkills] = useState<import("../lib/api").SkillView[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const requestRef = useRef(0);
  const reload = useCallback(() => {
    const request = ++requestRef.current;
    setSkills([]);
    setError(null);
    if (!workspaceId) {
      setLoading(false);
      return;
    }
    setLoading(true);
    void listSkills(workspaceId)
      .then((loaded) => {
        if (request === requestRef.current) setSkills(loaded);
      })
      .catch((reason) => {
        if (request === requestRef.current) setError(String(reason));
      })
      .finally(() => {
        if (request === requestRef.current) setLoading(false);
      });
  }, [workspaceId]);
  useEffect(() => {
    reload();
    return () => {
      requestRef.current += 1;
    };
  }, [reload]);
  if (!workspaceId) return <p className="text-sm text-muted">Select a workspace to see its skills.</p>;
  return (
    <div>
      <p className="mb-3 text-sm text-muted">
        Skills merge from global, project, and extension folders (project wins).
        Disabling takes effect on the next turn.
      </p>
      {loading && <p role="status" className="text-sm text-muted">Loading skills…</p>}
      {error && <p role="alert" className="mb-2 text-sm text-danger">{error}</p>}
      {!loading && !error && skills.length === 0 && <p className="text-sm text-muted">No skills found.</p>}
      <ul className="virtualized-list">
        {skills.map((skill) => (
          <li key={skill.name} className="mb-2 flex flex-wrap items-center gap-2 rounded border border-line px-3 py-2">
            <div>
              <span className="font-semibold">{skill.name}</span>{" "}
              <span className="text-xs text-muted">{skill.activation} · {skill.source || "disabled"}</span>
              {skill.description && <div className="text-xs text-muted">{skill.description}</div>}
            </div>
            <label className="ml-auto flex items-center gap-1 text-sm">
              <input
                type="checkbox"
                checked={skill.enabled}
                onChange={(e) => {
                  const enabled = e.target.checked;
                  void setSkillEnabled(skill.name, enabled)
                    .then(() => setSkills((current) => current.map((item) => item.name === skill.name ? { ...item, enabled } : item)))
                    .catch((reason) => setError(`Could not update skill: ${String(reason)}`));
                }}
              />
              Enabled
            </label>
          </li>
        ))}
      </ul>
    </div>
  );
}

function DiagnosticsTab({
  settings,
  refresh,
  report,
  reportError,
}: {
  settings: SettingsView;
  refresh: () => void;
  report: (message: string) => void;
  reportError: (message: string) => void;
}) {
  const [form, setForm] = useState<DiagnosticsSettings>(settings.diagnostics);
  useEffect(() => setForm(settings.diagnostics), [settings]);
  const save = async () => {
    if (!Number.isFinite(form.timeout_seconds) || form.timeout_seconds < 1) {
      reportError("Diagnostics timeout must be at least 1 second.");
      return;
    }
    try {
      await setDiagnostics(form);
      refresh();
      report("Diagnostics settings saved");
    } catch (err) {
      reportError(`Saving diagnostics settings failed: ${String(err)}`);
    }
  };
  return (
    <div className="space-y-3">
      <label className="flex items-center gap-2 text-sm">
        <input type="checkbox" checked={form.auto_run} onChange={(e) => setForm({ ...form, auto_run: e.target.checked })} />
        Auto-run diagnostics after edits
      </label>
      <label className="block text-sm">Check command override (blank = auto-detect)
        <input value={form.command ?? ""} onChange={(e) => setForm({ ...form, command: e.target.value || null })} className="mt-1 block w-full rounded border px-2 py-1 border-line bg-surface-1" />
      </label>
      <label className="block text-sm">Timeout (seconds)
        <input type="number" min={1} required value={form.timeout_seconds} onChange={(e) => {
          if (e.target.value === "") return;
          const value = Number(e.target.value);
          if (Number.isFinite(value)) setForm({ ...form, timeout_seconds: value });
        }} className="mt-1 block w-full rounded border px-2 py-1 bg-surface-1" />
      </label>
      <label className="flex items-center gap-2 text-sm">
        <input type="checkbox" checked={form.include_warnings} onChange={(e) => setForm({ ...form, include_warnings: e.target.checked })} />
        Include warnings (default: failures only)
      </label>
      <button
        type="button"
        onClick={() => void save()}
        className="rounded bg-accent px-3 py-1 text-sm text-on-accent"
      >
        Save diagnostics settings
      </button>
    </div>
  );
}

function GeneralTab({
  settings,
  themes,
  themeWarnings,
  refresh,
  report,
  reportError,
}: {
  settings: SettingsView;
  themes: import("../lib/api").Theme[];
  themeWarnings: string[];
  refresh: () => void;
  report: (message: string) => void;
  reportError: (message: string) => void;
}) {
  const [form, setForm] = useState<GeneralSettings>(settings.general);
  useEffect(() => setForm(settings.general), [settings]);
  const save = async () => {
    if (
      !Number.isFinite(form.turn_cap) || form.turn_cap < 1 ||
      !Number.isFinite(form.context_size_cap) || form.context_size_cap < 0 ||
      !Number.isFinite(form.checkpoint_retention) || form.checkpoint_retention < 0 ||
      !Number.isFinite(form.output_truncation_cap) || form.output_truncation_cap < 0
    ) {
      reportError("General numeric settings are outside their allowed ranges.");
      return;
    }
    try {
      await setSettings(form);
      refresh();
      report("General settings saved");
    } catch (err) {
      reportError(`Saving general settings failed: ${String(err)}`);
    }
  };
  const toggle = (label: string, key: "auto_approve_tools" | "secret_detection") => (
    <label className="flex items-center gap-2 text-sm">
      <input type="checkbox" checked={form[key]} onChange={(e) => setForm({ ...form, [key]: e.target.checked })} />
      {label}
    </label>
  );
  const select = (label: string, key: "thinking_card_default" | "steer_default" | "theme_mode" | "default_thinking" | "tokenizer", options: [string, string][]) => (
    <label className="block text-sm">
      {label}
      <select value={form[key] ?? ""} onChange={(e) => setForm({ ...form, [key]: e.target.value || null })} className="mt-1 block w-full rounded border px-2 py-1 border-line bg-surface-1">
        {options.map(([value, text]) => (
          <option key={value} value={value}>{text}</option>
        ))}
      </select>
    </label>
  );
  const numberField = (label: string, key: "context_size_cap" | "checkpoint_retention" | "output_truncation_cap" | "turn_cap") => (
    <label className="block text-sm">
      {label}
      <input type="number" min={key === "turn_cap" ? 1 : 0} required value={form[key]} onChange={(e) => {
        if (e.target.value === "") return;
        const value = Number(e.target.value);
        if (Number.isFinite(value)) setForm({ ...form, [key]: value });
      }} className="mt-1 block w-full rounded border px-2 py-1 bg-surface-1" />
    </label>
  );
  return (
    <div className="space-y-3">
      <label className="block text-sm">Default provider
        <select value={form.default_provider ?? ""} onChange={(e) => setForm({ ...form, default_provider: e.target.value || null })} className="mt-1 block w-full rounded border px-2 py-1 border-line bg-surface-1">
          <option value="">(none)</option>
          {settings.providers.map((provider) => (
            <option key={provider.id} value={provider.id}>{provider.name}</option>
          ))}
        </select>
      </label>
      <label className="block text-sm">Default model (id)
        <input value={form.default_model ?? ""} onChange={(e) => setForm({ ...form, default_model: e.target.value || null })} className="mt-1 block w-full rounded border px-2 py-1 bg-surface-1" />
      </label>
      {select("Default thinking", "default_thinking", [["", "(none)"], ["off", "Off"], ["low", "Low"], ["medium", "Medium"], ["high", "High"], ["max", "Max"]])}
      {toggle("Auto-approve tools", "auto_approve_tools")}
      {select("Tokenizer", "tokenizer", [["auto", "Auto (model-aware BPE)"], ["cl100k_base", "cl100k_base"], ["o200k_base", "o200k_base"], ["char", "Characters / 4 (fallback)"]])}
      {numberField("Turn cap (loop iterations)", "turn_cap")}
      <label className="block text-sm">Verification tools (comma-separated)
        <input value={form.verification_tools.join(", ")} onChange={(e) => setForm({ ...form, verification_tools: e.target.value.split(",").map((entry) => entry.trim()).filter(Boolean) })} className="mt-1 block w-full rounded border px-2 py-1 bg-surface-1" />
      </label>
      <label className="block text-sm">Theme
        <select
          value={form.theme}
          onChange={(e) => {
            const next = { ...form, theme: e.target.value };
            setForm(next);
            // Preview immediately; Save persists it.
            const theme = themes.find((entry) => entry.id === next.theme);
            if (theme) applyTheme(theme, next.theme_mode);
          }}
          className="mt-1 block w-full rounded border px-2 py-1 bg-surface-1"
        >
          {themes.map((theme) => (
            <option key={theme.id} value={theme.id}>{theme.name} (v{theme.version})</option>
          ))}
        </select>
      </label>
      {themeWarnings.map((warning) => (
        <p key={warning} role="alert" className="text-sm text-danger">{warning}</p>
      ))}
      <label className="block text-sm">Theme mode
        <select
          value={form.theme_mode ?? ""}
          onChange={(e) => {
            const next = { ...form, theme_mode: e.target.value };
            setForm(next);
            const theme = themes.find((entry) => entry.id === next.theme);
            if (theme) applyTheme(theme, next.theme_mode);
          }}
          className="mt-1 block w-full rounded border px-2 py-1 bg-surface-1"
        >
          <option value="system">System</option>
          <option value="light">Light</option>
          <option value="dark">Dark</option>
        </select>
      </label>
      {numberField("Context size cap (0 = uncapped)", "context_size_cap")}
      {select("Thinking-card default", "thinking_card_default", [["expanded", "Expanded"], ["collapsed", "Collapsed"]])}
      {select("Steer default", "steer_default", [["queue", "Queue"], ["steer", "Steer"]])}
      {numberField("Checkpoint retention (0 = default)", "checkpoint_retention")}
      {numberField("Output truncation cap, bytes (0 = default 32 KiB)", "output_truncation_cap")}
      {toggle("Secret detection (redact)", "secret_detection")}
      <button
        type="button"
        onClick={() => void save()}
        className="rounded bg-accent px-3 py-1 text-sm text-on-accent"
      >
        Save general settings
      </button>
    </div>
  );
}
