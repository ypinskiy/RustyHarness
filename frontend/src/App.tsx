import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { lazy, Suspense, useCallback, useEffect, useRef, useState } from "react";
import AskUserPanel, { type AskUserPrompt } from "./components/AskUserPanel";
import ApprovalCard from "./components/ApprovalCard";
import ChatPane from "./components/ChatPane";
import DiffView from "./components/DiffView";
import FileTree from "./components/FileTree";
import GitSection from "./components/GitSection";
import { ProjectSummary, TodoPanel } from "./components/ProjectPanels";
import { compactNow, forkSession, getSettings, listThemes, resumeWarnings, type ResumeWarning, type SettingsView as AppSettings, type Theme } from "./lib/api";
import { applyTheme } from "./lib/theme";
import Composer from "./components/Composer";
import Header from "./components/Header";
import Sidebar from "./components/Sidebar";
import type { Attachment } from "./lib/attachments";
import { estimateTokens, makeAttachment } from "./lib/attachments";
import {
  addWorkspace,
  createSession,
  deleteSession,
  gitDiff,
  gitStatus,
  listFiles,
  listModels,
  listProviders,
  listSessions,
  listTools,
  listWorkspaces,
  undoLastTurn,
  type RepoStatus,
  loadSession,
  pickFolder,
  selectWorkspace,
  renameWorkspace,
  renameSession,
  searchSessions,
  importSession,
  type ModelInfo,
  type ProviderView,
  type Session,
  type SessionView,
  type Workspace,
} from "./lib/api";
import { initialStreamState, reduceStream, type StreamEvent, type StreamState } from "./lib/reducer";

const SettingsView = lazy(() => import("./components/SettingsView"));

interface ApprovalPrompt {
  id: string;
  tool: string;
  args: unknown;
  side_effects: string;
  diff?: string | null;
}

interface ContextUsage {
  total: number;
  system: number;
  history: number;
  skills: number;
  attachments: number;
}

export default function App(): React.JSX.Element {
  const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
  const [workspaceId, setWorkspaceId] = useState<string | null>(null);
  const [sessions, setSessions] = useState<SessionView[]>([]);
  const [sessionId, setSessionId] = useState<string | null>(null);
  const [session, setSession] = useState<Session | null>(null);
  const [stream, setStream] = useState<StreamState>(initialStreamState());
  const [providers, setProviders] = useState<ProviderView[]>([]);
  const [providerId, setProviderId] = useState("");
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [model, setModel] = useState("");
  const [thinking, setThinking] = useState("medium");
  const [approval, setApproval] = useState<ApprovalPrompt | null>(null);
  const [askUser, setAskUser] = useState<AskUserPrompt | null>(null);
  const [status, setStatus] = useState("Ready");
  const [provenance, setProvenance] = useState<Record<string, boolean | null>>({});
  const [projectContent, setProjectContent] = useState<string | null>(null);
  const [todoContent, setTodoContent] = useState<string | null>(null);
  const [lastSent, setLastSent] = useState<string | null>(null);
  const [lastAttachments, setLastAttachments] = useState<Attachment[]>([]);
  const [showSettings, setShowSettings] = useState(false);
  const [resumeAlerts, setResumeAlerts] = useState<ResumeWarning[]>([]);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [themeCatalog, setThemeCatalog] = useState<Theme[]>([]);
  const [gitState, setGitState] = useState<RepoStatus | null>(null);
  const [diffPath, setDiffPath] = useState<string | null>(null);
  const [diffText, setDiffText] = useState("");
  const [diffStaged, setDiffStaged] = useState(false);
  const [contextWindow, setContextWindow] = useState<number | null>(null);
  const [usedTokens, setUsedTokens] = useState(0);
  const [composerText, setComposerText] = useState("");
  const [composerAttachments, setComposerAttachments] = useState<Attachment[]>([]);
  const [contextBreakdown, setContextBreakdown] = useState<{
    system: number | null;
    history: number | null;
    skills: number | null;
    attachments: number | null;
  }>({ system: null, history: null, skills: null, attachments: null });
  const handleContextChange = useCallback((text: string, attachments: Attachment[]) => {
    setComposerText(text);
    setComposerAttachments(attachments);
  }, []);
  const [sessionQuery, setSessionQuery] = useState("");
  const [searchResults, setSearchResults] = useState<SessionView[] | null>(null);
  const selectionRef = useRef<{ workspaceId: string | null; sessionId: string | null }>({
    workspaceId,
    sessionId,
  });
  useEffect(() => {
    selectionRef.current = { workspaceId, sessionId };
  }, [sessionId, workspaceId]);
  const sessionsRequestRef = useRef(0);
  const activeRunRef = useRef(0);
  const streamRevisionRef = useRef(0);

  const refreshGitStatus = useCallback(async (wsId: string) => {
    try {
      const status = await gitStatus(wsId);
      if (selectionRef.current.workspaceId === wsId) setGitState(status);
    } catch {
      if (selectionRef.current.workspaceId === wsId) setGitState(null);
    }
  }, []);

  const refreshProjectFiles = useCallback(async (wsId: string) => {
    try {
      const [project, todo] = await Promise.all([
        invoke<string>("read_project_file", { workspaceId: wsId, which: "project" }),
        invoke<string>("read_project_file", { workspaceId: wsId, which: "todo" }),
      ]);
      if (selectionRef.current.workspaceId === wsId) {
        setProjectContent(project);
        setTodoContent(todo);
      }
    } catch {
      if (selectionRef.current.workspaceId === wsId) {
        setProjectContent(null);
        setTodoContent(null);
      }
    }
  }, []);

  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) return;
    void listTools().then((view) =>
      setProvenance(Object.fromEntries(view.tools.map((tool) => [tool.name, tool.builtin]))),
    );
    let unlisten: (() => void) | undefined;
    void listen("loaded-change", () => {
      if (workspaceId) {
        void refreshProjectFiles(workspaceId);
        void refreshGitStatus(workspaceId);
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, [workspaceId]);

  const refreshWorkspaces = useCallback(async () => {
    const loaded = await listWorkspaces();
    setWorkspaces(loaded);
    return loaded;
  }, []);

  const refreshSessions = useCallback(async (id: string) => {
    const request = ++sessionsRequestRef.current;
    const loaded = await listSessions(id);
    if (request === sessionsRequestRef.current) setSessions(loaded);
    return loaded;
  }, []);

  const loadProviderModels = useCallback(async (
    providerId: string,
    providersList: ProviderView[],
    preferredModel?: string | null,
  ) => {
    const provider = providersList.find((entry) => entry.id === providerId);
    let fetched: ModelInfo[] = [];
    try {
      fetched = await listModels(providerId);
    } catch {
      // An unreachable provider must not blank the selector or
      // abort startup; fall back to its configured default.
      fetched = [];
    }
    if (fetched.length === 0 && provider?.default_model) {
      fetched = [{
        id: provider.default_model,
        context_window: null,
        capabilities: {
          context_window: null,
          max_output_tokens: null,
          supports_tools: null,
          supports_reasoning: null,
          supports_vision: null,
        },
      }];
    }
    setModels(fetched);
    const choice =
      (preferredModel && fetched.some((entry) => entry.id === preferredModel) ? preferredModel : undefined)
      ?? provider?.default_model
      ?? fetched[0]?.id
      ?? "";
    setModel(choice);
    return fetched;
  }, []);

  const openSession = useCallback(async (wsId: string, sessId: string) => {
    activeRunRef.current += 1;
    setApproval(null);
    setAskUser(null);
    setDiffPath(null);
    setDiffText("");
    setLastSent(null);
    setLastAttachments([]);
    const run = activeRunRef.current;
    selectionRef.current = { workspaceId: wsId, sessionId: sessId };
    const loaded = await loadSession(wsId, sessId);
    if (
      activeRunRef.current !== run ||
      selectionRef.current.workspaceId !== wsId ||
      selectionRef.current.sessionId !== sessId
    ) {
      return;
    }
    void resumeWarnings(wsId, sessId)
      .then((warnings) => {
        if (activeRunRef.current === run) setResumeAlerts(warnings);
      })
      .catch(() => {
        if (activeRunRef.current === run) setResumeAlerts([]);
      });
    setSession(loaded);
    setSessionId(sessId);
    setStream(initialStreamState(loaded.messages));
    void refreshProjectFiles(wsId);
    if (loaded.provider_id) setProviderId(loaded.provider_id);
    if (loaded.model) setModel(loaded.model);
  }, []);

  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) {
      setStatus("Running in a browser — the Rust backend is only reachable inside the Tauri app.");
      return;
    }
    void (async () => {
      const [loadedWorkspaces, loadedProviders, loadedSettings, loadedThemes] = await Promise.all([
        refreshWorkspaces(),
        listProviders(),
        getSettings().catch(() => null),
        listThemes().then((view) => view.themes).catch(() => []),
      ]);
      setThemeCatalog(loadedThemes);
      if (loadedSettings) {
        setSettings(loadedSettings);
        if (loadedSettings.general.default_thinking) {
          setThinking(loadedSettings.general.default_thinking);
        }
        const selected = loadedThemes.find((theme) => theme.id === loadedSettings.general.theme) ?? loadedThemes[0];
        if (selected) applyTheme(selected, loadedSettings.general.theme_mode);
      }
      setProviders(loadedProviders);
      const initialProvider =
        loadedProviders.find((entry) => entry.id === loadedSettings?.general.default_provider)
        ?? loadedProviders[0];
      if (initialProvider) {
        setProviderId(initialProvider.id);
        await loadProviderModels(initialProvider.id, loadedProviders, loadedSettings?.general.default_model);
      }
      if (loadedWorkspaces[0]) {
        setWorkspaceId(loadedWorkspaces[0].id);
        await selectWorkspace(loadedWorkspaces[0].id);
        const loadedSessions = await refreshSessions(loadedWorkspaces[0].id);
        if (loadedSessions[0]) {
          await openSession(loadedWorkspaces[0].id, loadedSessions[0].id);
        }
      }
    })();
  }, [loadProviderModels, openSession, refreshSessions, refreshWorkspaces]);

  useEffect(() => {
    if (providerId && model) {
      void invoke<number | null>("context_window", { providerId, model }).then(setContextWindow);
    }
  }, [providerId, model]);

  const handleStop = useCallback(async () => {
    if (!workspaceId || !sessionId) return;
    activeRunRef.current += 1;
    const run = activeRunRef.current;
    setApproval(null);
    setAskUser(null);
    setStream((current) => ({ ...current, running: false, lastError: null }));
    setStatus("Stopping…");
    try {
      await invoke("cancel_run");
      const loaded = await loadSession(workspaceId, sessionId);
      if (
        activeRunRef.current !== run ||
        selectionRef.current.workspaceId !== workspaceId ||
        selectionRef.current.sessionId !== sessionId
      ) {
        return;
      }
      setSession(loaded);
      setStream(initialStreamState(loaded.messages));
      setStatus("Stopped");
    } catch (error) {
      if (activeRunRef.current === run && selectionRef.current.sessionId === sessionId) {
        setStatus(`Could not stop run: ${String(error)}`);
      }
    }
  }, [sessionId, workspaceId]);

  const handleSend = useCallback(
    async (text: string, attachments: Attachment[]) => {
      if (!workspaceId || !sessionId) {
        setStatus("Select a workspace and session first.");
        return;
      }
      setApproval(null);
      setAskUser(null);
      setStream((current) => ({ ...current, lastError: null }));
      setLastSent(text);
      setLastAttachments(attachments);
      const runId = ++activeRunRef.current;
      const channel = new Channel<StreamEvent>();
      channel.onmessage = (event) => {
        if (
          activeRunRef.current !== runId ||
          selectionRef.current.workspaceId !== workspaceId ||
          selectionRef.current.sessionId !== sessionId
        ) {
          return;
        }
        streamRevisionRef.current += 1;
        setStream((current) => reduceStream(current, event));
        if (event.type === "turn_done") {
          // A queued batch emits one turn_done per turn on this channel.
          // Keep the channel alive for later turns; a newer event makes
          // any in-flight session refresh stale.
          const refreshRevision = streamRevisionRef.current;
          setStatus(`Turn done (${event.status})`);
          void loadSession(workspaceId, sessionId)
            .then((loaded) => {
              if (
                activeRunRef.current !== runId ||
                streamRevisionRef.current !== refreshRevision ||
                selectionRef.current.workspaceId !== workspaceId ||
                selectionRef.current.sessionId !== sessionId
              ) {
                return;
              }
              setSession(loaded);
              // Compaction can rewrite the persisted transcript; rebuild the
              // view from it instead of leaving a stale pre-compaction stream.
              setStream(initialStreamState(loaded.messages));
            })
            .catch((error) => {
              if (
                activeRunRef.current === runId &&
                streamRevisionRef.current === refreshRevision &&
                selectionRef.current.sessionId === sessionId
              ) {
                setStatus(`Could not refresh session: ${String(error)}`);
              }
            });
          void refreshSessions(workspaceId);
        }
      };
      const approvalChannel = new Channel<ApprovalPrompt>();
      approvalChannel.onmessage = (prompt) => {
        if (activeRunRef.current === runId && selectionRef.current.sessionId === sessionId) {
          setApproval(prompt);
        }
      };
      const askUserChannel = new Channel<AskUserPrompt>();
      askUserChannel.onmessage = (prompt) => {
        if (activeRunRef.current === runId && selectionRef.current.sessionId === sessionId) {
          setAskUser(prompt);
        }
      };
      try {
        await invoke("send_message", {
          channel,
          approvalChannel,
          askUserChannel,
          workspaceId,
          sessionId,
          text,
          providerId,
          model,
          thinking,
          attachments,
        });
      } catch (error) {
        if (
          activeRunRef.current !== runId ||
          selectionRef.current.workspaceId !== workspaceId ||
          selectionRef.current.sessionId !== sessionId
        ) {
          return;
        }
        const message = String(error);
        setStream((current) => ({ ...current, running: false, lastError: message }));
        setStatus(`Could not send message: ${message}`);
      }
    },
    [model, providerId, refreshSessions, sessionId, thinking, workspaceId],
  );

  const handleSelectWorkspace = useCallback(
    async (id: string) => {
      activeRunRef.current += 1;
      setApproval(null);
      setAskUser(null);
      setDiffPath(null);
      setDiffText("");
      selectionRef.current = { workspaceId: id, sessionId: null };
      setSession(null);
      setSessionId(null);
      setStream(initialStreamState());
      await invoke("cancel_run");
      setSessionQuery("");
      setSearchResults(null);
      setWorkspaceId(id);
      await selectWorkspace(id);
      void refreshGitStatus(id);
      const loaded = await refreshSessions(id);
      if (loaded[0]) {
        await openSession(id, loaded[0].id);
      } else {
        const created = await createSession(id);
        await openSession(id, created.id);
      }
    },
    [openSession, refreshSessions],
  );

  const handleRenameWorkspace = useCallback(
    async (id: string, name: string) => {
      try {
        await renameWorkspace(id, name);
        await refreshWorkspaces();
        setStatus(`Workspace renamed to ${name}`);
      } catch (error) {
        setStatus(`Could not rename workspace: ${String(error)}`);
      }
    },
    [refreshWorkspaces],
  );

  const handleRenameSession = useCallback(
    async (id: string, title: string) => {
      if (!workspaceId) return;
      try {
        await renameSession(workspaceId, id, title);
        await refreshSessions(workspaceId);
        if (sessionId === id) {
          setSession((current) => (current ? { ...current, title } : current));
        }
        setStatus(`Session renamed to ${title}`);
      } catch (error) {
        setStatus(`Could not rename session: ${String(error)}`);
      }
    },
    [refreshSessions, sessionId, workspaceId],
  );

  const handleSearchSessions = useCallback(
    async (query: string) => {
      setSessionQuery(query);
      if (!workspaceId) return;
      if (!query.trim()) {
        setSearchResults(null);
        return;
      }
      try {
        setSearchResults(await searchSessions(workspaceId, query));
      } catch (error) {
        setStatus(`Session search failed: ${String(error)}`);
      }
    },
    [workspaceId],
  );

  const handleImportSession = useCallback(
    async (json: string) => {
      if (!workspaceId) return;
      activeRunRef.current += 1;
      try {
        await invoke("cancel_run");
        const imported = await importSession(workspaceId, json);
        await refreshSessions(workspaceId);
        setSessionQuery("");
        setSearchResults(null);
        await openSession(workspaceId, imported.id);
        setStatus(`Imported session ${imported.title}`);
      } catch (error) {
        setStatus(`Could not import session: ${String(error)}`);
      }
    },
    [openSession, refreshSessions, workspaceId],
  );

  const handleNewSession = useCallback(async () => {
    if (!workspaceId) return;
    activeRunRef.current += 1;
    await invoke("cancel_run");
    const created = await createSession(workspaceId);
    await refreshSessions(workspaceId);
    await openSession(workspaceId, created.id);
  }, [openSession, refreshSessions, workspaceId]);

  const handleUndo = useCallback(async () => {
    if (!workspaceId || !sessionId) return;
    activeRunRef.current += 1;
    const report = await undoLastTurn(workspaceId, sessionId);
    if (report.conflicts.length > 0) {
      setStatus(`Undo refused: conflicts in ${report.conflicts.join(", ")}`);
    } else {
      setStatus(`Undid last turn (${report.restored.length} file(s) restored)`);
      await openSession(workspaceId, sessionId);
    }
    void refreshGitStatus(workspaceId);
  }, [openSession, refreshGitStatus, sessionId, workspaceId]);

  const handleSelectDiffFile = useCallback(
    async (path: string, staged: boolean) => {
      if (!workspaceId) return;
      setDiffPath(path);
      setDiffStaged(staged);
      try {
        setDiffText(await gitDiff(workspaceId, path, staged));
      } catch {
        setDiffText("(no diff)");
      }
    },
    [workspaceId],
  );

  const editedPaths = new Set(
    stream.messages.flatMap((message) =>
      message.blocks.flatMap((block) =>
        block.type === "tool_call" &&
        (block.tool === "write" || block.tool === "edit") &&
        block.status === "succeeded" &&
        typeof (block.args as Record<string, unknown>)?.path === "string"
          ? [(block.args as Record<string, unknown>).path as string]
          : [],
      ),
    ),
  );
  const modifiedPaths = new Set(
    (gitState?.staged ?? []).concat(gitState?.unstaged ?? [], gitState?.untracked ?? []).map((entry) => entry.path),
  );

  const handleFork = useCallback(
    async (messageId: string) => {
      if (!workspaceId || !sessionId) return;
      activeRunRef.current += 1;
      try {
        await invoke("cancel_run");
        const forked = await forkSession(workspaceId, sessionId, messageId);
        setStatus(`Forked session ${forked.id.slice(0, 8)}…`);
        await openSession(workspaceId, forked.id);
      } catch (err) {
        setStatus(`Fork failed: ${String(err)}`);
      }
    },
    [openSession, sessionId, workspaceId],
  );

  const handleCompact = useCallback(async () => {
    if (!workspaceId || !sessionId) return;
    activeRunRef.current += 1;
    try {
      const result = await compactNow(workspaceId, sessionId);
      setStatus(result.message);
      if (result.compacted) {
        await openSession(workspaceId, sessionId);
      }
    } catch (err) {
      setStatus(`Compaction failed: ${String(err)}`);
    }
  }, [openSession, sessionId, workspaceId]);

  const lastCompactionBlock = [...stream.messages]
    .reverse()
    .flatMap((message) => message.blocks)
    .find((block) => block.type === "compaction");

  const estimatedUsedTokens = stream.messages.reduce(
    (sum, message) =>
      sum +
      message.blocks.reduce((inner, block) => {
        if (block.type === "text" || block.type === "thinking" || block.type === "compaction") {
          return inner + estimateTokens(block.text);
        }
        if (block.type === "tool_result") return inner + estimateTokens(block.content);
        if (block.type === "tool_call") {
          return inner + estimateTokens(JSON.stringify(block.args) ?? "");
        }
        return inner;
      }, 0),
    0,
  );

  const estimatedAttachmentTokens = composerAttachments.reduce(
    (sum, attachment) => sum + estimateTokens(attachment.content),
    0,
  );
  const estimatedTotal =
    estimatedUsedTokens + estimateTokens(composerText) + estimatedAttachmentTokens;

  useEffect(() => {
    const fallback = () => {
      setUsedTokens(estimatedTotal);
      setContextBreakdown({
        system: null,
        history: estimatedUsedTokens + estimateTokens(composerText),
        skills: null,
        attachments: estimatedAttachmentTokens,
      });
    };
    if (!model || !workspaceId || !("__TAURI_INTERNALS__" in window)) {
      fallback();
      return;
    }
    const timeout = window.setTimeout(() => {
      void invoke<ContextUsage>("context_usage", {
        workspaceId,
        messages: stream.messages,
        model,
        draft: composerText,
        attachments: composerAttachments,
      })
        .then((usage) => {
          setUsedTokens(usage.total);
          setContextBreakdown({
            system: usage.system,
            history: usage.history,
            skills: usage.skills,
            attachments: usage.attachments,
          });
        })
        .catch(fallback);
    }, 100);
    return () => window.clearTimeout(timeout);
  }, [
    composerAttachments,
    composerText,
    estimatedAttachmentTokens,
    estimatedTotal,
    estimatedUsedTokens,
    model,
    stream.messages,
    workspaceId,
  ]);

  return (
    <div className="flex h-screen flex-col">
      <Header
        providers={providers}
        providerId={providerId}
        onProviderChange={(id) => {
          setProviderId(id);
          void loadProviderModels(id, providers);
        }}
        models={models}
        model={model}
        onModelChange={setModel}
        thinking={thinking}
        onThinkingChange={setThinking}
        onUndo={() => void handleUndo()}
        undoDisabled={stream.running}
        onOpenSettings={() => setShowSettings(true)}
        onCompact={() => void handleCompact()}
        compactDisabled={stream.running || !sessionId}
        lastCompaction={lastCompactionBlock && lastCompactionBlock.type === 'compaction' ? `Compacted ${lastCompactionBlock.compacted_turn_count} turns · ${lastCompactionBlock.tokens_before} → ${lastCompactionBlock.tokens_after} tokens (est.)` : null}
        context={
          contextWindow
            ? {
                used: usedTokens,
                total: contextWindow,
                estimated: true,
                breakdown: contextBreakdown,
              }
            : null
        }
      />
      {showSettings && (
        <Suspense fallback={<div className="p-4 text-sm">Loading settings…</div>}>
        <SettingsView
          onClose={() => setShowSettings(false)}
          onSaved={() => {
            void (async () => {
              const [loadedProviders, loaded, themeView] = await Promise.all([
                listProviders(),
                getSettings().catch(() => null),
                listThemes().catch(() => null),
              ]);
              setProviders(loadedProviders);
              if (themeView) setThemeCatalog(themeView.themes);
              if (loaded) {
                setSettings(loaded);
                const catalog = themeView?.themes ?? themeCatalog;
                const selected = catalog.find((theme) => theme.id === loaded.general.theme) ?? catalog[0];
                if (selected) applyTheme(selected, loaded.general.theme_mode);
                // Pick up providers/models/defaults added in
                // Settings, even when the saved provider is new.
                const target = loaded.general.default_provider ?? providerId;
                if (target) {
                  setProviderId(target);
                  void loadProviderModels(target, loadedProviders, loaded.general.default_model);
                }
              }
            })();
          }}
          workspaceId={workspaceId}
        />
        </Suspense>
      )}
      <div
        className={showSettings ? "hidden" : "flex flex-1 overflow-hidden"}
        aria-hidden={showSettings}
      >
        <Sidebar
          workspaces={workspaces}
          selectedWorkspaceId={workspaceId}
          sessions={searchResults ?? sessions}
          selectedSessionId={sessionId}
          onSelectWorkspace={(id) => void handleSelectWorkspace(id)}
          onAddWorkspace={async () => {
            try {
              const picked = await pickFolder();
              if (!picked) return;
              const added = await addWorkspace(picked);
              await refreshWorkspaces();
              await handleSelectWorkspace(added.id);
            } catch (err) {
              setStatus(`Could not add workspace: ${String(err)}`);
            }
          }}
          onNewSession={() => void handleNewSession()}
          onSelectSession={(id) => {
            if (workspaceId) {
              activeRunRef.current += 1;
              setSessionQuery("");
              setSearchResults(null);
              void invoke("cancel_run").then(() => openSession(workspaceId, id));
            }
          }}
          onDeleteSession={(id) => {
            if (!workspaceId) return;
            const wsId = workspaceId;
            activeRunRef.current += 1;
            void invoke("cancel_run")
              .then(() => deleteSession(wsId, id))
              .then(async () => {
                const remaining = await refreshSessions(wsId);
                if (selectionRef.current.workspaceId !== wsId) return;
                if (sessionId === id) {
                  if (remaining[0]) {
                    await openSession(wsId, remaining[0].id);
                  } else {
                    selectionRef.current = { workspaceId: wsId, sessionId: null };
                    setSession(null);
                    setSessionId(null);
                    setStream(initialStreamState());
                    setDiffPath(null);
                  }
                }
              })
              .catch((error) => setStatus(`Could not delete session: ${String(error)}`));
          }}
          onRenameWorkspace={(id, name) => void handleRenameWorkspace(id, name)}
          onRenameSession={(id, title) => void handleRenameSession(id, title)}
          onSearchSessions={(query) => void handleSearchSessions(query)}
          onImportSession={(json) => void handleImportSession(json)}
          searchQuery={sessionQuery}
          stats={
            session
              ? `${session.stats.turn_count} turns \u00b7 \u2191 ${session.stats.prompt_tokens} \u2193 ${session.stats.completion_tokens} \u00b7 active ${(session.stats.active_ms / 1000).toFixed(0)}s`
              : undefined
          }
        >
          {workspaceId && (
            <FileTree
              key={workspaceId}
              load={async (path) => invoke("list_tree", { workspaceId, path })}
              edited={editedPaths}
              modified={modifiedPaths}
            />
          )}
          <GitSection
            status={gitState}
            selectedPath={diffPath}
            onSelectFile={(path, staged) => void handleSelectDiffFile(path, staged)}
            onRefresh={() => {
              if (workspaceId) void refreshGitStatus(workspaceId);
            }}
          />
        </Sidebar>
        <main className="flex flex-1 flex-col overflow-hidden">
          {diffPath && (
            <DiffView
              path={diffPath}
              diff={diffText}
              staged={diffStaged}
              onToggleStaged={(staged) => void handleSelectDiffFile(diffPath, staged)}
            />
          )}
          <ProjectSummary content={projectContent} />
          <TodoPanel content={todoContent} />
          <div className="flex-1 overflow-hidden">
            {resumeAlerts.length > 0 && (
            <div role="alert" className="mx-4 mt-2 rounded border border-warning bg-warning-bg px-3 py-2 text-sm bg-warning-bg">
              {resumeAlerts.map((warning, index) => (
                <p key={index}>
                  {warning.kind === "version_changed" && (
                    <>`{warning.tool}` was v{warning.was} when this session ran; it is now v{warning.now} — history shows what it did then.</>
                  )}
                  {warning.kind === "disabled" && <>`{warning.tool}` is currently disabled.</>}
                  {warning.kind === "removed" && <>`{warning.tool}` was removed.</>}
                </p>
              ))}
            </div>
          )}
          <ChatPane
              messages={stream.messages}
              turns={session?.turns ?? []}
              provenance={provenance}
              onFork={(messageId) => void handleFork(messageId)}
              thinkingCardDefault={settings?.general.thinking_card_default}
            />
          </div>
          {stream.lastError && (
            <section aria-label="Error" className="border-t border-danger bg-danger-bg px-4 py-2 bg-danger-bg">
              <p className="text-sm text-danger">{stream.lastError}</p>
              {lastSent && (
                <button
                  type="button"
                  onClick={() => void handleSend(lastSent, lastAttachments)}
                  className="mt-1 rounded bg-danger px-3 py-1 text-sm font-semibold text-on-accent"
                >
                  Retry
                </button>
              )}
            </section>
          )}
          {approval && (
            <ApprovalCard
              prompt={approval}
              onAnswer={(id, decision) => {
                void invoke("answer_approval", { id, decision });
                setApproval(null);
              }}
            />
          )}
          <AskUserPanel
            prompt={askUser}
            onAnswer={(id, answer) => {
              void invoke("answer_ask_user", { id, answer });
              setAskUser(null);
            }}
          />
          <Composer
            key={`${workspaceId ?? ""}:${sessionId ?? ""}`}
            defaultSteerMode={settings?.general.steer_default}
            running={stream.running}
            onSend={(text, attachments) => void handleSend(text, attachments)}
            onStop={() => void handleStop()}
            onEnqueue={(text, attachments) =>
              void invoke("enqueue_message", { text, attachments })
            }
            onSteer={(text, attachments) =>
              void invoke("steer_message", { text, attachments })
            }
            onDequeue={(index) => void invoke("dequeue_message", { index })}
            onPickFiles={async (query) =>
              workspaceId ? listFiles(workspaceId, query) : []
            }
            onAttachFile={async (path) => {
              if (!workspaceId) throw new Error("Select a workspace first");
              const content = await invoke<string>("read_attachment", { workspaceId, path });
              return makeAttachment(path, content);
            }}
            onContextChange={handleContextChange}
          />
          <footer className="border-t border-line px-4 py-1 text-xs text-muted border-line">
            {status}
            {session && ` · ${session.stats.turn_count} turns · ↑ ${session.stats.prompt_tokens} ↓ ${session.stats.completion_tokens} tokens`}
          </footer>
        </main>
      </div>
    </div>
  );
}
