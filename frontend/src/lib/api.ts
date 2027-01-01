import { invoke } from "@tauri-apps/api/core";

export interface Workspace {
  id: string;
  path: string;
  name: string;
  last_opened_at: string;
}

export interface SessionView {
  id: string;
  workspace_id: string;
  title: string;
  updated_at: string;
  turn_count: number;
}

export interface SessionStats {
  prompt_tokens: number;
  completion_tokens: number;
  active_ms: number;
  idle_ms: number;
  turn_count: number;
  tool_calls: number;
  mutations: number;
}

export interface TurnRecord {
  turn: number;
  model: string;
  prompt_tokens: number;
  completion_tokens: number;
  total_tokens: number;
  estimated: boolean;
  active_ms: number;
  idle_ms: number;
  tool_calls: number;
  mutations: number;
  verified: boolean;
  verification_enabled?: boolean;
  started_at: string;
}

export type Block =
  | {
      type: "text";
      text: string;
      started_at?: string | null;
      finished_at?: string | null;
      duration_ms?: number | null;
    }
  | {
      type: "thinking";
      text: string;
      collapsed: boolean;
      started_at?: string | null;
      finished_at?: string | null;
      duration_ms?: number | null;
    }
  | {
      type: "tool_call";
      id: string;
      tool: string;
      tool_version?: string | null;
      args: unknown;
      status: "pending" | "running" | "succeeded" | "failed" | "denied";
      redacted: boolean;
      result?: string | null;
      collapsed: boolean;
      started_at?: string | null;
      finished_at?: string | null;
      duration_ms?: number | null;
    }
  | {
      type: "tool_result";
      tool_call_id: string;
      tool: string;
      content: string;
      is_error: boolean;
      redacted: boolean;
      details?: unknown;
    }
  | {
      type: "compaction";
      text: string;
      compacted_turn_count: number;
      kept_turn_count: number;
      model: string;
      tokens_before: number;
      tokens_after: number;
      started_at?: string | null;
      finished_at?: string | null;
      duration_ms?: number | null;
    };

export interface Message {
  id: string;
  role: "user" | "assistant" | "tool" | "system";
  created_at: string;
  steered: boolean;
  internal?: boolean;
  blocks: Block[];
}

export interface Session {
  id: string;
  workspace_id: string;
  title: string;
  created_at: string;
  updated_at: string;
  schema_version: number;
  provider_id: string | null;
  model: string | null;
  stats: SessionStats;
  messages: Message[];
  archived_messages: Message[];
  turns: TurnRecord[];
  tool_versions: Record<string, string>;
}

export const PROVIDER_PRESETS: { name: string; baseUrl: string }[] = [
  { name: "OpenAI", baseUrl: "https://api.openai.com/v1" },
  { name: "OpenRouter", baseUrl: "https://openrouter.ai/api/v1" },
  { name: "LM Studio", baseUrl: "http://localhost:1234/v1" },
  { name: "Ollama", baseUrl: "http://localhost:11434/v1" },
  { name: "vLLM", baseUrl: "http://localhost:8000/v1" },
  { name: "LocalAI", baseUrl: "http://localhost:8080/v1" },
];

export interface ProviderView {
  id: string;
  name: string;
  base_url: string | null;
  default_model: string | null;
  thinking_style: string | null;
  has_key: boolean;
  headers: Record<string, string>;
}

export interface ToolView {
  name: string;
  description: string;
  args_schema: unknown;
  side_effects: string;
  version: string;
  builtin: boolean | null;
  enabled: boolean;
  workspace_enabled?: boolean | null;
  workspace_auto_approve?: boolean | null;
  missing?: boolean;
}

export interface GeneralSettings {
  default_provider: string | null;
  default_model: string | null;
  default_thinking: string | null;
  auto_approve_tools: boolean;
  context_size_cap: number;
  thinking_card_default: string;
  steer_default: string;
  checkpoint_retention: number;
  output_truncation_cap: number;
  secret_detection: boolean;
  theme: string;
  theme_mode: string;
  tokenizer: string;
  turn_cap: number;
  verification_tools: string[];
}

export interface DiagnosticsSettings {
  auto_run: boolean;
  command: string | null;
  timeout_seconds: number;
  include_warnings: boolean;
}

export interface CompactionSettings {
  enabled: boolean;
  trigger_percent: number;
  keep_last_turns: number;
  max_summary_tokens: number;
  use_active_model: boolean;
  compaction_provider_id: string | null;
  compaction_model: string | null;
  preserve_open_tasks: boolean;
  preserve_files_changed: boolean;
  preserve_decisions: boolean;
  preserve_errors: boolean;
  preserve_pending_tool_results: boolean;
}

export interface ModelCapabilityOverrides {
  context_window: number | null;
  max_output_tokens: number | null;
  supports_tools: boolean | null;
  supports_reasoning: boolean | null;
  supports_vision: boolean | null;
}

export interface SettingsView {
  general: GeneralSettings;
  diagnostics: DiagnosticsSettings;
  compaction: CompactionSettings;
  providers: ProviderView[];
  model_overrides: Record<string, ModelCapabilityOverrides>;
}

export interface ModelCapabilities {
  context_window: number | null;
  max_output_tokens: number | null;
  supports_tools: boolean | null;
  supports_reasoning: boolean | null;
  supports_vision: boolean | null;
}

export interface ModelInfo {
  id: string;
  context_window: number | null;
  capabilities: ModelCapabilities;
}

export interface ProviderInput {
  id: string;
  name: string;
  base_url: string | null;
  default_model: string | null;
  headers: Record<string, string>;
  thinking_style?: string | null;
}

export interface ConnectionTest {
  ok: boolean;
  detail: string;
  model_count: number;
}

export interface McpServerView {
  id: string;
  config: {
    transport: "stdio" | "http";
    command: string | null;
    args: string[];
    env: Record<string, string>;
    url: string | null;
    headers: Record<string, string>;
    enabled: boolean;
  };
  healthy: boolean;
}

export interface AttachmentInput {
  name: string;
  content: string;
}

export async function listWorkspaces(): Promise<Workspace[]> {
  return invoke("list_workspaces");
}

export async function addWorkspace(path: string): Promise<Workspace> {
  return invoke("add_workspace", { path });
}

export async function selectWorkspace(id: string): Promise<void> {
  return invoke("select_workspace", { id });
}

export async function renameWorkspace(id: string, name: string): Promise<void> {
  return invoke("rename_workspace", { id, name });
}

export type ResumeWarning =
  | { kind: "version_changed"; tool: string; was: string; now: string }
  | { kind: "disabled"; tool: string }
  | { kind: "removed"; tool: string };

export async function resumeWarnings(workspaceId: string, sessionId: string): Promise<ResumeWarning[]> {
  return invoke("resume_warnings", { workspaceId, sessionId });
}

export async function listSessions(workspaceId: string): Promise<SessionView[]> {
  return invoke("list_sessions", { workspaceId });
}

export async function searchSessions(
  workspaceId: string,
  query: string,
): Promise<SessionView[]> {
  return invoke("search_sessions", { workspaceId, query });
}

export async function importSession(
  workspaceId: string,
  json: string,
): Promise<SessionView> {
  return invoke("import_session", { workspaceId, json });
}

export async function createSession(workspaceId: string): Promise<SessionView> {
  return invoke("create_session", { workspaceId });
}

export async function loadSession(
  workspaceId: string,
  sessionId: string,
): Promise<Session> {
  return invoke("load_session", { workspaceId, sessionId });
}

export async function deleteSession(
  workspaceId: string,
  sessionId: string,
): Promise<void> {
  return invoke("delete_session", { workspaceId, sessionId });
}

export async function renameSession(
  workspaceId: string,
  sessionId: string,
  title: string,
): Promise<void> {
  return invoke("rename_session", { workspaceId, sessionId, title });
}

export async function forkSession(
  workspaceId: string,
  sessionId: string,
  messageId: string,
): Promise<SessionView> {
  return invoke("fork_session", { workspaceId, sessionId, messageId });
}

export async function exportSession(
  workspaceId: string,
  sessionId: string,
  format: "markdown" | "json" | "jsonl",
): Promise<string> {
  return invoke("export_session", { workspaceId, sessionId, format });
}

export async function listProviders(): Promise<ProviderView[]> {
  return invoke("list_providers");
}

export interface CompactNowView {
  compacted: boolean;
  message: string;
  tokens_before: number | null;
  tokens_after: number | null;
}

export async function compactNow(workspaceId: string, sessionId: string): Promise<CompactNowView> {
  return invoke("compact_now", { workspaceId, sessionId });
}

export async function compactionStatus(): Promise<{ last_error: string | null; failure_count: number }> {
  return invoke("compaction_status");
}

export async function listModels(providerId: string): Promise<ModelInfo[]> {
  return invoke("list_models", { providerId });
}

export interface Theme {
  id: string;
  name: string;
  version: string;
  description: string;
  colors: { light: Record<string, string>; dark: Record<string, string> };
  typography: Record<string, string>;
  spacing: Record<string, string>;
  radius: Record<string, string>;
  components: unknown;
  background?: Record<string, string>;
  builtin?: boolean;
}

export async function listThemes(): Promise<{ themes: Theme[]; warnings: string[] }> {
  return invoke("list_themes");
}

export async function listTools(
  workspaceId?: string | null,
): Promise<{ tools: ToolView[]; errors: string[] }> {
  return invoke("list_tools", { workspaceId });
}

export async function setToolEnabled(name: string, enabled: boolean): Promise<void> {
  return invoke("set_tool_enabled", { name, enabled });
}

export async function setWorkspaceToolPolicy(
  workspaceId: string,
  name: string,
  enabled: boolean | null,
  autoApprove: boolean | null,
): Promise<void> {
  return invoke("set_workspace_tool_policy", {
    workspaceId,
    name,
    enabled,
    autoApprove,
  });
}

export async function restoreBuiltinTool(id: string): Promise<void> {
  return invoke("restore_builtin_tool", { id });
}

export async function pickFolder(): Promise<string | null> {
  return invoke("pick_folder");
}

export async function listFiles(
  workspaceId: string,
  query: string,
): Promise<string[]> {
  return invoke("list_files", { workspaceId, query });
}

export async function getSettings(): Promise<SettingsView> {
  return invoke("get_settings");
}

export async function setSettings(general: GeneralSettings): Promise<void> {
  return invoke("set_settings", { general });
}

export async function setCompaction(compaction: CompactionSettings): Promise<CompactionSettings> {
  return invoke("set_compaction", { compaction });
}

export async function setDiagnostics(diagnostics: DiagnosticsSettings): Promise<void> {
  return invoke("set_diagnostics", { diagnostics });
}

export async function saveProvider(input: ProviderInput): Promise<void> {
  return invoke("save_provider", { input });
}

export async function deleteProvider(id: string): Promise<void> {
  return invoke("delete_provider", { id });
}

export async function duplicateProvider(id: string): Promise<ProviderView> {
  return invoke("duplicate_provider", { id });
}

export async function setApiKey(id: string, key: string): Promise<boolean> {
  return invoke("set_api_key", { id, key });
}

export async function fetchModels(
  input: ProviderInput,
  apiKey?: string,
): Promise<ModelInfo[]> {
  return invoke("fetch_models", { input, apiKey });
}

export async function testConnection(
  input: ProviderInput,
  apiKey?: string,
): Promise<ConnectionTest> {
  return invoke("test_connection", { input, apiKey });
}

export async function listMcpServers(): Promise<McpServerView[]> {
  return invoke("list_mcp_servers");
}

export async function saveMcpServer(
  id: string,
  config: McpServerView["config"],
): Promise<void> {
  return invoke("save_mcp_server", { id, config });
}

export async function deleteMcpServer(id: string): Promise<void> {
  return invoke("delete_mcp_server", { id });
}

export async function setMcpEnabled(id: string, enabled: boolean): Promise<void> {
  return invoke("set_mcp_enabled", { id, enabled });
}

export async function saveModelOverride(
  key: string,
  overrides: ModelCapabilityOverrides,
): Promise<void> {
  return invoke("save_model_override", { key, overrides });
}

export interface SkillView {
  name: string;
  description: string;
  activation: string;
  source: string;
  enabled: boolean;
}

export async function listSkills(workspaceId: string): Promise<SkillView[]> {
  return invoke("list_skills", { workspaceId });
}

export async function setSkillEnabled(name: string, enabled: boolean): Promise<void> {
  return invoke("set_skill_enabled", { name, enabled });
}

export interface ExtensionView {
  id: string;
  name: string;
  version: string;
  description: string;
  enabled: boolean;
  tool_definitions: { name: string; description: string; version: string; side_effects: string; args_schema: unknown }[];
}

export async function listExtensions(): Promise<{ extensions: ExtensionView[]; warnings: string[] }> {
  return invoke("list_extensions");
}

export async function setExtensionEnabled(id: string, enabled: boolean): Promise<void> {
  return invoke("set_extension_enabled", { id, enabled });
}

export async function openToolsFolder(): Promise<void> {
  return invoke("open_tools_folder");
}

export interface PathStatus {
  path: string;
  staged: boolean;
}

export interface RepoStatus {
  branch: string | null;
  ahead: number;
  behind: number;
  staged: PathStatus[];
  unstaged: PathStatus[];
  untracked: PathStatus[];
  changed_count: number;
}

export async function gitStatus(workspaceId: string): Promise<RepoStatus> {
  return invoke("git_status", { workspaceId });
}

export async function gitDiff(
  workspaceId: string,
  path: string,
  staged: boolean,
): Promise<string> {
  return invoke("git_diff", { workspaceId, path, staged });
}

export async function undoLastTurn(
  workspaceId: string,
  sessionId: string,
): Promise<{ restored: string[]; unrestored: string[]; conflicts: string[] }> {
  return invoke("undo_last_turn", { workspaceId, sessionId });
}
