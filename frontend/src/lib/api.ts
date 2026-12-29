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

export interface ProviderView {
  id: string;
  name: string;
  base_url: string | null;
  default_model: string | null;
  has_key: boolean;
}

export interface ModelInfo {
  id: string;
  name: string;
  context_window: number | null;
}

export interface ToolView {
  name: string;
  description: string;
  args_schema: unknown;
  side_effects: string;
  version: string;
  builtin: boolean | null;
  enabled: boolean;
}

export interface SettingsView {
  default_provider: string | null;
  default_model: string | null;
  default_thinking: string | null;
  providers: ProviderView[];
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

export async function listSessions(workspaceId: string): Promise<SessionView[]> {
  return invoke("list_sessions", { workspaceId });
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

export async function listModels(providerId: string): Promise<ModelInfo[]> {
  return invoke("list_models", { providerId });
}

export async function listTools(): Promise<{ tools: ToolView[]; errors: string[] }> {
  return invoke("list_tools");
}

export async function setToolEnabled(name: string, enabled: boolean): Promise<void> {
  return invoke("set_tool_enabled", { name, enabled });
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
