import { useEffect, useState } from "react";
import {
  deleteMcpServer,
  deleteProvider,
  duplicateProvider,
  fetchModels,
  getSettings,
  listExtensions,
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

interface SettingsViewProps {
  onClose: () => void;
  onSaved: () => void;
  workspaceId?: string | null;
}

export default function SettingsView({ onClose, onSaved, workspaceId }: SettingsViewProps) {
  const [settings, setSettingsState] = useState<SettingsView | null>(null);
  const [tab, setTab] = useState<Tab>("providers");
  const [status, setStatus] = useState("");

  useEffect(() => {
    void getSettings().then(setSettingsState);
  }, []);

  if (!settings) return <div className="p-4 text-sm">Loading settings…</div>;

  const report = (message: string) => {
    setStatus(message);
    onSaved();
  };

  return (
    <div role="dialog" aria-label="Settings" className="p-4">
      <div className="mb-3 flex items-center">
        <h1 className="text-lg font-semibold">Settings</h1>
        <button
          type="button"
          onClick={onClose}
          className="ml-auto rounded border border-neutral-300 px-2 py-1 text-sm dark:border-neutral-700"
        >
          Close
        </button>
      </div>
      <div className="mb-4 flex gap-1" role="tablist" aria-label="Settings sections">
        {(
          [
            ["providers", "Providers"],
            ["tools", "Tools"],
            ["skills", "Skills"],
            ["compaction", "Compaction"],
            ["mcp", "MCP"],
            ["extensions", "Extensions"],
            ["diagnostics", "Diagnostics"],
            ["general", "General"],
          ] as [Tab, string][]
        ).map(([id, label]) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={tab === id}
            onClick={() => setTab(id)}
            className={`rounded px-3 py-1 text-sm ${
              tab === id ? "bg-neutral-800 text-white dark:bg-white dark:text-neutral-900" : "border border-neutral-300 dark:border-neutral-700"
            }`}
          >
            {label}
          </button>
        ))}
      </div>
      {status && (
        <p role="status" className="mb-3 text-sm text-green-700 dark:text-green-400">
          {status}
        </p>
      )}
      {tab === "providers" && (
        <ProvidersTab settings={settings} refresh={() => void getSettings().then(setSettingsState)} report={report} />
      )}
      {tab === "tools" && <ToolsTab />}
      {tab === "skills" && <SkillsTab workspaceId={workspaceId} />}
      {tab === "compaction" && (
        <CompactionTab settings={settings} refresh={() => void getSettings().then(setSettingsState)} report={report} />
      )}
      {tab === "mcp" && <McpTab />}
      {tab === "extensions" && <ExtensionsTab />}
      {tab === "diagnostics" && (
        <DiagnosticsTab settings={settings} refresh={() => void getSettings().then(setSettingsState)} report={report} />
      )}
      {tab === "general" && (
        <GeneralTab settings={settings} refresh={() => void getSettings().then(setSettingsState)} report={report} />
      )}
    </div>
  );
}

function ProvidersTab({
  settings,
  refresh,
  report,
}: {
  settings: SettingsView;
  refresh: () => void;
  report: (message: string) => void;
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
      headers: {},
    });
    setApiKeyValue("");
    setModels([]);
    setTestResult("");
  };

  const doFetchModels = async () => {
    try {
      const found = await fetchModels(form);
      setModels(found);
      setTestResult(`${found.length} model(s) fetched`);
    } catch (err) {
      setTestResult(`Fetch failed: ${String(err)}`);
    }
  };

  const doTest = async () => {
    const result = await testConnection(form);
    setTestResult(result.ok ? result.detail : `Connection failed: ${result.detail}`);
  };

  const doSave = async () => {
    await saveProvider(form);
    if (apiKey.trim()) {
      await setApiKey(form.id, apiKey.trim());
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
            className="rounded border border-neutral-300 px-2 py-1 text-xs dark:border-neutral-700"
          >
            + {preset.name}
          </button>
        ))}
        <button
          type="button"
          onClick={() => startNew()}
          className="rounded border border-neutral-300 px-2 py-1 text-xs dark:border-neutral-700"
        >
          + Custom
        </button>
      </div>
      <ul>
        {settings.providers.map((provider) => (
          <li key={provider.id} className="mb-2 flex items-center gap-2 rounded border border-neutral-300 px-3 py-2 dark:border-neutral-700">
            <div>
              <span className="font-semibold">{provider.name}</span>{" "}
              <span className="font-mono text-xs text-neutral-500">{provider.base_url}</span>
              {provider.default_model && (
                <span className="text-xs text-neutral-500"> · default: {provider.default_model}</span>
              )}
              {provider.has_key && <span className="ml-2 rounded bg-green-100 px-1 text-xs dark:bg-green-950">key saved</span>}
            </div>
            <div className="ml-auto flex gap-1">
              <button type="button" onClick={() => startEdit(provider)} className="rounded border px-2 py-0.5 text-xs dark:border-neutral-700">
                Edit
              </button>
              <button
                type="button"
                onClick={() => void duplicateProvider(provider.id).then(() => { refresh(); report("Provider duplicated"); })}
                className="rounded border px-2 py-0.5 text-xs dark:border-neutral-700"
              >
                Duplicate
              </button>
              <button
                type="button"
                onClick={() => void deleteProvider(provider.id).then(() => { refresh(); report("Provider deleted"); })}
                className="rounded border px-2 py-0.5 text-xs dark:border-neutral-700"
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
          className="mt-4 space-y-2 rounded border border-neutral-300 p-3 dark:border-neutral-700"
          onSubmit={(event) => { event.preventDefault(); void doSave(); }}
        >
          <label className="block text-sm">Name
            <input value={form.name} onChange={(e) => setForm({ ...form, name: e.target.value })} className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900" />
          </label>
          <label className="block text-sm">ID
            <input value={form.id} disabled={Boolean(editing)} onChange={(e) => setForm({ ...form, id: e.target.value })} className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900" />
          </label>
          <label className="block text-sm">Base URL
            <input value={form.base_url ?? ""} onChange={(e) => setForm({ ...form, base_url: e.target.value || null })} className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900" />
          </label>
          <label className="block text-sm">API key {editing?.has_key && "(masked — leave blank to keep)"}
            <input type="password" autoComplete="off" value={apiKey} onChange={(e) => setApiKeyValue(e.target.value)} placeholder="••••••••" className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900" />
          </label>
          <div className="flex gap-2">
            <button type="button" onClick={() => void doFetchModels()} className="rounded border px-3 py-1 text-sm dark:border-neutral-700">
              Fetch models
            </button>
            <button type="button" onClick={() => void doTest()} className="rounded border px-3 py-1 text-sm dark:border-neutral-700">
              Test connection
            </button>
          </div>
          {testResult && <p role="status" className="text-sm">{testResult}</p>}
          {models.length > 0 && (
            <label className="block text-sm">Fetched models (click to set as default)
              <select value={selectedModel} onChange={(e) => { setSelectedModel(e.target.value); setForm({ ...form, default_model: e.target.value || null }); }} className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900">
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
            <ModelOverrides form={form} models={models} onSaved={report} />
          )}
          <div className="flex gap-2">
            <button type="submit" className="rounded bg-neutral-800 px-3 py-1 text-sm text-white dark:bg-white dark:text-neutral-900">
              Save provider
            </button>
            <button type="button" onClick={() => { setForm({ id: "", name: "", base_url: null, default_model: null, headers: {} }); setEditing(null); }} className="rounded border px-3 py-1 text-sm dark:border-neutral-700">
              Cancel
            </button>
          </div>
        </form>
      ) : (
        <p className="text-sm text-neutral-500">Pick a preset or add a custom provider to edit one.</p>
      )}
    </div>
  );
}

function ModelOverrides({
  form,
  models,
  onSaved,
}: {
  form: ProviderInput;
  models: ModelInfo[];
  onSaved: (message: string) => void;
}) {
  const [reasoning, setReasoning] = useState<Record<string, boolean | null>>({});
  return (
    <div className="rounded bg-neutral-100 p-2 dark:bg-neutral-900">
      <h3 className="text-sm font-semibold">Capability overrides (win over probed values)</h3>
      {models.map((model) => (
        <div key={model.id} className="mt-1 flex items-center gap-2 text-sm">
          <span className="font-mono">{model.id}</span>
          <span className="text-xs text-neutral-500">
            {model.capabilities.supports_reasoning === null
              ? "reasoning: unknown → no thinking sent"
              : model.capabilities.supports_reasoning
                ? "reasoning: yes"
                : "reasoning: no"}
          </span>
          <label className="ml-auto text-xs">
            Override reasoning:
            <select
              aria-label={`${model.id} reasoning override`}
              value={reasoning[model.id] === undefined ? "" : reasoning[model.id] ? "yes" : "no"}
              onChange={(e) => setReasoning({ ...reasoning, [model.id]: e.target.value === "" ? null : e.target.value === "yes" })}
              className="ml-1 rounded border px-1 dark:border-neutral-700 dark:bg-neutral-900"
            >
              <option value="">(probed)</option>
              <option value="yes">Yes</option>
              <option value="no">No</option>
            </select>
          </label>
          <button
            type="button"
            onClick={() =>
              void saveModelOverride(`${form.id}:${model.id}`, {
                context_window: null,
                max_output_tokens: null,
                supports_tools: null,
                supports_reasoning: reasoning[model.id] ?? null,
                supports_vision: null,
              }).then(() => onSaved(`Override saved for ${model.id}`))
            }
            className="rounded border px-2 py-0.5 text-xs dark:border-neutral-700"
          >
            Save override
          </button>
        </div>
      ))}
    </div>
  );
}

function ToolsTab() {
  const [tools, setTools] = useState<ToolView[]>([]);
  const [errors, setErrors] = useState<string[]>([]);
  useEffect(() => {
    void listTools().then((view) => { setTools(view.tools); setErrors(view.errors); });
  }, []);
  return (
    <div>
      <p role="alert" className="mb-3 rounded border border-amber-400 bg-amber-50 px-3 py-2 text-sm dark:bg-amber-950">
        Adding, editing, or removing tool folders requires a restart. Enable/disable takes effect immediately.
      </p>
      <button type="button" onClick={() => void openToolsFolder()} className="mb-3 rounded border px-3 py-1 text-sm dark:border-neutral-700">
        Open tools folder
      </button>
      {errors.map((error) => (
        <p key={error} role="alert" className="mb-2 text-sm text-red-600">{error}</p>
      ))}
      <ul>
        {tools.map((tool) => (
          <li key={tool.name} className="mb-2 flex items-center gap-2 rounded border border-neutral-300 px-3 py-2 dark:border-neutral-700">
            <div>
              <span className="font-semibold">{tool.name}</span>{" "}
              <span className="text-xs text-neutral-500">v{tool.version}</span>
              {tool.builtin && <span className="ml-2 rounded bg-blue-100 px-1 text-xs dark:bg-blue-950">builtin</span>}
              <div className="text-xs text-neutral-500">{tool.description}</div>
            </div>
            <label className="ml-auto flex items-center gap-1 text-sm">
              <input
                type="checkbox"
                checked={tool.enabled}
                onChange={(e) => void setToolEnabled(tool.name, e.target.checked).then(() => setTools(tools.map((t) => (t.name === tool.name ? { ...t, enabled: e.target.checked } : t))))}
              />
              Enabled
            </label>
            {tool.builtin && !tool.enabled && (
              <button
                type="button"
                onClick={() => void restoreBuiltinTool(tool.name).then(() => void listTools().then((view) => setTools(view.tools)))}
                className="rounded border px-2 py-0.5 text-xs dark:border-neutral-700"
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
}: {
  settings: SettingsView;
  refresh: () => void;
  report: (message: string) => void;
}) {
  const [form, setForm] = useState<CompactionSettings>(settings.compaction);
  useEffect(() => setForm(settings.compaction), [settings]);
  const save = async () => {
    const effective = await setCompaction(form);
    setForm(effective);
    refresh();
    report(`Compaction saved (trigger ${effective.trigger_percent}%, keep last ${effective.keep_last_turns})`);
  };
  const numberField = (label: string, key: keyof CompactionSettings, min: number, max: number) => (
    <label className="block text-sm">
      {label}
      <input
        type="number"
        min={min}
        max={max}
        value={String(form[key])}
        onChange={(e) => setForm({ ...form, [key]: Number(e.target.value) })}
        className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900"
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
            <input value={form.compaction_provider_id ?? ""} onChange={(e) => setForm({ ...form, compaction_provider_id: e.target.value || null })} className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900" />
          </label>
          <label className="block text-sm">Compaction model
            <input value={form.compaction_model ?? ""} onChange={(e) => setForm({ ...form, compaction_model: e.target.value || null })} className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900" />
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
      <button type="button" onClick={() => void save()} className="rounded bg-neutral-800 px-3 py-1 text-sm text-white dark:bg-white dark:text-neutral-900">
        Save compaction settings
      </button>
    </div>
  );
}

function McpTab() {
  const [servers, setServers] = useState<McpServerView[]>([]);
  const [id, setId] = useState("");
  const [transport, setTransport] = useState<"stdio" | "http">("stdio");
  const [command, setCommand] = useState("");
  const [args, setArgs] = useState("");
  const [url, setUrl] = useState("");

  const reload = () => void listMcpServers().then(setServers);
  useEffect(reload, []);

  const save = async () => {
    await saveMcpServer(id, {
      transport,
      command: transport === "stdio" ? command || null : null,
      args: transport === "stdio" ? args.split(/\s+/).filter(Boolean) : [],
      env: {},
      url: transport === "http" ? url || null : null,
      headers: {},
      enabled: true,
    });
    setId("");
    setCommand("");
    setArgs("");
    setUrl("");
    reload();
  };

  return (
    <div>
      <p role="alert" className="mb-3 rounded border border-amber-400 bg-amber-50 px-3 py-2 text-sm dark:bg-amber-950">
        MCP servers connect at launch — add, edit, or remove servers, then restart the app.
      </p>
      <ul>
        {servers.map((server) => (
          <li key={server.id} className="mb-2 flex items-center gap-2 rounded border border-neutral-300 px-3 py-2 dark:border-neutral-700">
            <div>
              <span className="font-semibold">{server.id}</span>{" "}
              <span className="text-xs text-neutral-500">
                {server.config.transport} · {server.config.transport === "stdio" ? server.config.command : server.config.url}
              </span>
              <span className={`ml-2 rounded px-1 text-xs ${server.healthy ? "bg-green-100 dark:bg-green-950" : "bg-red-100 dark:bg-red-950"}`}>
                {server.healthy ? "healthy" : "unhealthy"}
              </span>
            </div>
            <div className="ml-auto flex items-center gap-1">
              <label className="flex items-center gap-1 text-xs">
                <input
                  type="checkbox"
                  checked={server.config.enabled}
                  onChange={(e) => void setMcpEnabled(server.id, e.target.checked).then(reload)}
                />
                Enabled
              </label>
              <button type="button" onClick={() => void deleteMcpServer(server.id).then(reload)} className="rounded border px-2 py-0.5 text-xs dark:border-neutral-700">
                Delete
              </button>
            </div>
          </li>
        ))}
      </ul>
      <form aria-label="MCP server form" className="mt-4 space-y-2 rounded border border-neutral-300 p-3 dark:border-neutral-700" onSubmit={(e) => { e.preventDefault(); void save(); }}>
        <label className="block text-sm">Server ID
          <input value={id} onChange={(e) => setId(e.target.value)} required className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900" />
        </label>
        <label className="block text-sm">Transport
          <select value={transport} onChange={(e) => setTransport(e.target.value as "stdio" | "http")} className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900">
            <option value="stdio">stdio (subprocess)</option>
            <option value="http">Streamable HTTP</option>
          </select>
        </label>
        {transport === "stdio" ? (
          <>
            <label className="block text-sm">Command
              <input value={command} onChange={(e) => setCommand(e.target.value)} className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900" />
            </label>
            <label className="block text-sm">Args (space-separated)
              <input value={args} onChange={(e) => setArgs(e.target.value)} className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900" />
            </label>
          </>
        ) : (
          <label className="block text-sm">URL
            <input value={url} onChange={(e) => setUrl(e.target.value)} className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900" />
          </label>
        )}
        <button type="submit" className="rounded bg-neutral-800 px-3 py-1 text-sm text-white dark:bg-white dark:text-neutral-900">
          Add server
        </button>
      </form>
    </div>
  );
}

function ExtensionsTab() {
  const [view, setView] = useState<{ extensions: import("../lib/api").ExtensionView[]; warnings: string[] }>({ extensions: [], warnings: [] });
  const reload = () => void listExtensions().then(setView);
  useEffect(reload, []);
  return (
    <div>
      <p className="mb-3 text-sm text-neutral-500">
        Global, declarative only — extensions contribute skills, context files, and tool definitions.
        They never execute code. Enable/disable applies to new turns immediately.
      </p>
      {view.warnings.map((warning) => (
        <p key={warning} role="alert" className="mb-2 rounded border border-amber-400 bg-amber-50 px-3 py-2 text-sm dark:bg-amber-950">
          {warning}
        </p>
      ))}
      {view.extensions.length === 0 && <p className="text-sm text-neutral-500">No extensions installed.</p>}
      <ul>
        {view.extensions.map((extension) => (
          <li key={extension.id} className="mb-2 rounded border border-neutral-300 px-3 py-2 dark:border-neutral-700">
            <div className="flex items-center gap-2">
              <div>
                <span className="font-semibold">{extension.name}</span>{" "}
                <span className="font-mono text-xs text-neutral-500">v{extension.version}</span>
                <div className="text-xs text-neutral-500">{extension.description}</div>
              </div>
              <label className="ml-auto flex items-center gap-1 text-sm">
                <input
                  type="checkbox"
                  checked={extension.enabled}
                  onChange={(e) => void setExtensionEnabled(extension.id, e.target.checked).then(reload)}
                />
                Enabled
              </label>
            </div>
            {extension.tool_definitions.length > 0 && (
              <p className="mt-1 text-xs text-neutral-500">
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
  const [error, setError] = useState("");
  useEffect(() => {
    if (!workspaceId) return;
    void listSkills(workspaceId)
      .then(setSkills)
      .catch((err) => setError(String(err)));
  }, [workspaceId]);
  if (!workspaceId) return <p className="text-sm text-neutral-500">Select a workspace to see its skills.</p>;
  if (error) return <p role="alert" className="text-sm text-red-600">{error}</p>;
  return (
    <div>
      <p className="mb-3 text-sm text-neutral-500">
        Skills merge from global, project, and extension folders (project wins).
        Disabling takes effect on the next turn.
      </p>
      {skills.length === 0 && <p className="text-sm text-neutral-500">No skills found.</p>}
      <ul>
        {skills.map((skill) => (
          <li key={skill.name} className="mb-2 flex items-center gap-2 rounded border border-neutral-300 px-3 py-2 dark:border-neutral-700">
            <div>
              <span className="font-semibold">{skill.name}</span>{" "}
              <span className="text-xs text-neutral-500">{skill.activation} · {skill.source || "disabled"}</span>
              {skill.description && <div className="text-xs text-neutral-500">{skill.description}</div>}
            </div>
            <label className="ml-auto flex items-center gap-1 text-sm">
              <input
                type="checkbox"
                checked={skill.enabled}
                onChange={(e) => void setSkillEnabled(skill.name, e.target.checked).then(() => setSkills(skills.map((s) => (s.name === skill.name ? { ...s, enabled: e.target.checked } : s))))}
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
}: {
  settings: SettingsView;
  refresh: () => void;
  report: (message: string) => void;
}) {
  const [form, setForm] = useState<DiagnosticsSettings>(settings.diagnostics);
  useEffect(() => setForm(settings.diagnostics), [settings]);
  return (
    <div className="space-y-3">
      <label className="flex items-center gap-2 text-sm">
        <input type="checkbox" checked={form.auto_run} onChange={(e) => setForm({ ...form, auto_run: e.target.checked })} />
        Auto-run diagnostics after edits
      </label>
      <label className="block text-sm">Check command override (blank = auto-detect)
        <input value={form.command ?? ""} onChange={(e) => setForm({ ...form, command: e.target.value || null })} className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900" />
      </label>
      <label className="block text-sm">Timeout (seconds)
        <input type="number" min={1} value={form.timeout_seconds} onChange={(e) => setForm({ ...form, timeout_seconds: Number(e.target.value) })} className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900" />
      </label>
      <label className="flex items-center gap-2 text-sm">
        <input type="checkbox" checked={form.include_warnings} onChange={(e) => setForm({ ...form, include_warnings: e.target.checked })} />
        Include warnings (default: failures only)
      </label>
      <button
        type="button"
        onClick={() => void setDiagnostics(form).then(() => { refresh(); report("Diagnostics settings saved"); })}
        className="rounded bg-neutral-800 px-3 py-1 text-sm text-white dark:bg-white dark:text-neutral-900"
      >
        Save diagnostics settings
      </button>
    </div>
  );
}

function GeneralTab({
  settings,
  refresh,
  report,
}: {
  settings: SettingsView;
  refresh: () => void;
  report: (message: string) => void;
}) {
  const [form, setForm] = useState<GeneralSettings>(settings.general);
  useEffect(() => setForm(settings.general), [settings]);
  const toggle = (label: string, key: "auto_approve_tools" | "secret_detection") => (
    <label className="flex items-center gap-2 text-sm">
      <input type="checkbox" checked={form[key]} onChange={(e) => setForm({ ...form, [key]: e.target.checked })} />
      {label}
    </label>
  );
  const select = (label: string, key: "thinking_card_default" | "steer_default" | "theme", options: [string, string][]) => (
    <label className="block text-sm">
      {label}
      <select value={form[key]} onChange={(e) => setForm({ ...form, [key]: e.target.value })} className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900">
        {options.map(([value, text]) => (
          <option key={value} value={value}>{text}</option>
        ))}
      </select>
    </label>
  );
  const numberField = (label: string, key: "context_size_cap" | "checkpoint_retention" | "output_truncation_cap") => (
    <label className="block text-sm">
      {label}
      <input type="number" min={0} value={form[key]} onChange={(e) => setForm({ ...form, [key]: Number(e.target.value) })} className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900" />
    </label>
  );
  return (
    <div className="space-y-3">
      <label className="block text-sm">Default provider
        <select value={form.default_provider ?? ""} onChange={(e) => setForm({ ...form, default_provider: e.target.value || null })} className="mt-1 block w-full rounded border px-2 py-1 dark:border-neutral-700 dark:bg-neutral-900">
          <option value="">(none)</option>
          {settings.providers.map((provider) => (
            <option key={provider.id} value={provider.id}>{provider.name}</option>
          ))}
        </select>
      </label>
      {toggle("Auto-approve tools", "auto_approve_tools")}
      {numberField("Context size cap (0 = uncapped)", "context_size_cap")}
      {select("Thinking-card default", "thinking_card_default", [["expanded", "Expanded"], ["collapsed", "Collapsed"]])}
      {select("Steer default", "steer_default", [["queue", "Queue"], ["steer", "Steer"]])}
      {numberField("Checkpoint retention (0 = default)", "checkpoint_retention")}
      {numberField("Output truncation cap, bytes (0 = uncapped)", "output_truncation_cap")}
      {toggle("Secret detection (redact)", "secret_detection")}
      {select("Theme", "theme", [["system", "System"], ["light", "Light"], ["dark", "Dark"]])}
      <button
        type="button"
        onClick={() => void setSettings(form).then(() => { refresh(); report("General settings saved"); })}
        className="rounded bg-neutral-800 px-3 py-1 text-sm text-white dark:bg-white dark:text-neutral-900"
      >
        Save general settings
      </button>
    </div>
  );
}
