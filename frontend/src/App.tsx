import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
import AskUserPanel, { type AskUserPrompt } from "./components/AskUserPanel";
import ApprovalCard from "./components/ApprovalCard";
import ChatPane from "./components/ChatPane";
import DiffView from "./components/DiffView";
import FileTree, { type TreeEntry } from "./components/FileTree";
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
  const [gitLoading, setGitLoading] = useState(true);
  const [gitError, setGitError] = useState<string | null>(null);
  const [diffPath, setDiffPath] = useState<string | null>(null);
  const [diffText, setDiffText] = useState("");
  const [diffStaged, setDiffStaged] = useState(false);
  const [contextWindow, setContextWindow] = useState<number | null>(null);
  const [modelsLoading, setModelsLoading] = useState(false);
  const [approvalPending, setApprovalPending] = useState(false);
  const [askUserPending, setAskUserPending] = useState(false);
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
  const providerModelsRequestRef = useRef(0);
  const contextWindowRequestRef = useRef(0);
  const contextUsageRequestRef = useRef(0);
  const sessionSearchRequestRef = useRef(0);
  const sessionSearchTimerRef = useRef<number | undefined>(undefined);
  const gitRequestRef = useRef(0);
  const diffRequestRef = useRef(0);
  const activeRunRef = useRef(0);
  const streamRevisionRef = useRef(0);
  const settingsTriggerRef = useRef<HTMLElement | null>(null);

  const resetSessionSearch = useCallback(() => {
    sessionSearchRequestRef.current += 1;
    if (sessionSearchTimerRef.current !== undefined) {
      window.clearTimeout(sessionSearchTimerRef.current);
      sessionSearchTimerRef.current = undefined;
    }
    setSessionQuery("");
    setSearchResults(null);
  }, []);

  useEffect(() => () => {
    if (sessionSearchTimerRef.current !== undefined) {
      window.clearTimeout(sessionSearchTimerRef.current);
    }
    sessionSearchRequestRef.current += 1;
  }, []);

  const refreshGitStatus = useCallback(async (wsId: string) => {
    const request = ++gitRequestRef.current;
    if (selectionRef.current.workspaceId === wsId) {
      setGitLoading(true);
      setGitError(null);
    }
    try {
      const status = await gitStatus(wsId);
      if (request === gitRequestRef.current && selectionRef.current.workspaceId === wsId) {
        setGitState(status);
        setGitError(null);
      }
    } catch (error) {
      if (request === gitRequestRef.current && selectionRef.current.workspaceId === wsId) {
        setGitState(null);
        setGitError(String(error));
      }
    } finally {
      if (request === gitRequestRef.current && selectionRef.current.workspaceId === wsId) {
        setGitLoading(false);
      }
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
    const request = ++providerModelsRequestRef.current;
    setModelsLoading(true);
    const provider = providersList.find((entry) => entry.id === providerId);
    let fetched: ModelInfo[] = [];
    try {
      fetched = await listModels(providerId);
    } catch {
      // An unreachable provider must not blank the selector or
      // abort startup; fall back to its configured default.
      fetched = [];
    }
    if (request !== providerModelsRequestRef.current) return fetched;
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
    setModelsLoading(false);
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
    setResumeAlerts([]);
    setProjectContent(null);
    setTodoContent(null);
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
      setGitLoading(false);
      setStatus("Running in a browser — the Rust backend is only reachable inside the Tauri app.");
      return;
    }
    let cancelled = false;
    void (async () => {
      try {
        const [loadedWorkspaces, loadedProviders, loadedSettings, loadedThemes] = await Promise.all([
          refreshWorkspaces(),
          listProviders(),
          getSettings().catch(() => null),
          listThemes().then((view) => view.themes).catch(() => []),
        ]);
        if (cancelled) return;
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
          if (cancelled) return;
        }
        if (loadedWorkspaces[0] && !cancelled) {
          const initialWorkspace = loadedWorkspaces[0];
          selectionRef.current = { workspaceId: initialWorkspace.id, sessionId: null };
          setWorkspaceId(initialWorkspace.id);
          setGitLoading(true);
          await selectWorkspace(initialWorkspace.id);
          if (cancelled || selectionRef.current.workspaceId !== initialWorkspace.id) return;
          void refreshGitStatus(initialWorkspace.id);
          let loadedSessions = await refreshSessions(initialWorkspace.id);
          if (cancelled || selectionRef.current.workspaceId !== initialWorkspace.id) return;
          if (!loadedSessions[0]) {
            const created = await createSession(initialWorkspace.id);
            if (cancelled || selectionRef.current.workspaceId !== initialWorkspace.id) return;
            loadedSessions = await refreshSessions(initialWorkspace.id);
            if (cancelled || selectionRef.current.workspaceId !== initialWorkspace.id) return;
            if (!loadedSessions.some((entry) => entry.id === created.id)) {
              loadedSessions = [created, ...loadedSessions];
              setSessions(loadedSessions);
            }
          }
          if (loadedSessions[0] && !cancelled && selectionRef.current.workspaceId === initialWorkspace.id) {
            await openSession(initialWorkspace.id, loadedSessions[0].id);
          }
        }
      } catch (error) {
        if (!cancelled) setStatus(`Could not initialize the app: ${String(error)}`);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [loadProviderModels, openSession, refreshGitStatus, refreshSessions, refreshWorkspaces]);

  useEffect(() => {
    const request = ++contextWindowRequestRef.current;
    let active = true;
    if (!providerId || !model) {
      setContextWindow(null);
      return () => {
        active = false;
      };
    }
    setContextWindow(null);
    void invoke<number | null>("context_window", { providerId, model })
      .then((value) => {
        if (active && request === contextWindowRequestRef.current) setContextWindow(value);
      })
      .catch(() => {
        if (active && request === contextWindowRequestRef.current) setContextWindow(null);
      });
    return () => {
      active = false;
    };
  }, [providerId, model]);

  const handleStop = useCallback(async () => {
    if (!workspaceId || !sessionId) return;
    const run = activeRunRef.current;
    setStatus("Stopping…");
    try {
      await invoke("cancel_run");
    } catch (error) {
      if (activeRunRef.current === run && selectionRef.current.sessionId === sessionId) {
        setStatus(`Could not stop run: ${String(error)}`);
      }
      return;
    }
    if (
      activeRunRef.current !== run ||
      selectionRef.current.workspaceId !== workspaceId ||
      selectionRef.current.sessionId !== sessionId
    ) {
      return;
    }
    activeRunRef.current += 1;
    const stoppedRun = activeRunRef.current;
    setApproval(null);
    setAskUser(null);
    setStream((current) => ({ ...current, running: false, lastError: null }));
    try {
      const loaded = await loadSession(workspaceId, sessionId);
      if (
        activeRunRef.current !== stoppedRun ||
        selectionRef.current.workspaceId !== workspaceId ||
        selectionRef.current.sessionId !== sessionId
      ) {
        return;
      }
      setSession(loaded);
      setStream(initialStreamState(loaded.messages));
      setStatus("Stopped");
    } catch (error) {
      if (activeRunRef.current === stoppedRun && selectionRef.current.sessionId === sessionId) {
        setStatus(`Stopped; could not refresh session: ${String(error)}`);
      }
    }
  }, [sessionId, workspaceId]);

  const handleSend = useCallback(
    async (text: string, attachments: Attachment[]) => {
      if (!workspaceId || !sessionId) {
        setStatus("Select a workspace and session first.");
        return;
      }
      if (!providerId || !model) {
        setStatus("Select a provider and model first.");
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
      resetSessionSearch();
      setApproval(null);
      setAskUser(null);
      setDiffPath(null);
      setDiffText("");
      setGitState(null);
      setGitError(null);
      setGitLoading(true);
      selectionRef.current = { workspaceId: id, sessionId: null };
      setSession(null);
      setSessionId(null);
      setStream(initialStreamState());
      try {
        await invoke("cancel_run");
        setWorkspaceId(id);
        await selectWorkspace(id);
        void refreshGitStatus(id);
        let loaded = await refreshSessions(id);
        if (!loaded[0]) {
          const created = await createSession(id);
          loaded = await refreshSessions(id);
          if (!loaded.some((entry) => entry.id === created.id)) {
            loaded = [created, ...loaded];
            if (selectionRef.current.workspaceId === id) setSessions(loaded);
          }
        }
        if (loaded[0]) await openSession(id, loaded[0].id);
      } catch (error) {
        setStatus(`Could not select workspace: ${String(error)}`);
      }
    },
    [openSession, refreshGitStatus, refreshSessions, resetSessionSearch],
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
    (query: string) => {
      setSessionQuery(query);
      const request = ++sessionSearchRequestRef.current;
      if (sessionSearchTimerRef.current !== undefined) {
        window.clearTimeout(sessionSearchTimerRef.current);
        sessionSearchTimerRef.current = undefined;
      }
      if (!workspaceId || !query.trim()) {
        setSearchResults(null);
        return;
      }
      sessionSearchTimerRef.current = window.setTimeout(() => {
        sessionSearchTimerRef.current = undefined;
        void searchSessions(workspaceId, query)
          .then((results) => {
            if (
              request === sessionSearchRequestRef.current &&
              selectionRef.current.workspaceId === workspaceId
            ) {
              setSearchResults(results);
            }
          })
          .catch((error) => {
            if (request === sessionSearchRequestRef.current) {
              setStatus(`Session search failed: ${String(error)}`);
            }
          });
      }, 200);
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
        resetSessionSearch();
        await openSession(workspaceId, imported.id);
        setStatus(`Imported session ${imported.title}`);
      } catch (error) {
        setStatus(`Could not import session: ${String(error)}`);
      }
    },
    [openSession, refreshSessions, resetSessionSearch, workspaceId],
  );

  const handleNewSession = useCallback(async () => {
    if (!workspaceId) return;
    activeRunRef.current += 1;
    try {
      await invoke("cancel_run");
      resetSessionSearch();
      const created = await createSession(workspaceId);
      const refreshed = await refreshSessions(workspaceId);
      if (!refreshed.some((entry) => entry.id === created.id) && selectionRef.current.workspaceId === workspaceId) {
        setSessions([created, ...refreshed]);
      }
      await openSession(workspaceId, created.id);
    } catch (error) {
      setStatus(`Could not create session: ${String(error)}`);
    }
  }, [openSession, refreshSessions, resetSessionSearch, workspaceId]);

  const handleUndo = useCallback(async () => {
    if (!workspaceId || !sessionId) return;
    activeRunRef.current += 1;
    try {
      const report = await undoLastTurn(workspaceId, sessionId);
      if (report.conflicts.length > 0) {
        setStatus(`Undo refused: conflicts in ${report.conflicts.join(", ")}`);
      } else {
        setStatus(`Undid last turn (${report.restored.length} file(s) restored)`);
        await openSession(workspaceId, sessionId);
      }
      void refreshGitStatus(workspaceId);
    } catch (error) {
      setStatus(`Could not undo last turn: ${String(error)}`);
    }
  }, [openSession, refreshGitStatus, sessionId, workspaceId]);

  const handleSelectDiffFile = useCallback(
    async (path: string, staged: boolean) => {
      if (!workspaceId) return;
      const request = ++diffRequestRef.current;
      setDiffPath(path);
      setDiffStaged(staged);
      setDiffText("Loading diff…");
      try {
        const diff = await gitDiff(workspaceId, path, staged);
        if (request === diffRequestRef.current && selectionRef.current.workspaceId === workspaceId) {
          setDiffText(diff);
        }
      } catch (error) {
        if (request === diffRequestRef.current && selectionRef.current.workspaceId === workspaceId) {
          setDiffText(`Could not load diff: ${String(error)}`);
        }
      }
    },
    [workspaceId],
  );

  const editedPaths = useMemo(() => new Set(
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
  ), [stream.messages]);
  const modifiedPaths = useMemo(() => new Set(
    (gitState?.staged ?? []).concat(gitState?.unstaged ?? [], gitState?.untracked ?? []).map((entry) => entry.path),
  ), [gitState]);

  const handleFork = useCallback(
    async (messageId: string) => {
      if (!workspaceId || !sessionId) return;
      activeRunRef.current += 1;
      try {
        await invoke("cancel_run");
        const forked = await forkSession(workspaceId, sessionId, messageId);
        const refreshed = await refreshSessions(workspaceId);
        if (!refreshed.some((entry) => entry.id === forked.id) && selectionRef.current.workspaceId === workspaceId) {
          setSessions([forked, ...refreshed]);
        }
        setStatus(`Forked session ${forked.id.slice(0, 8)}…`);
        await openSession(workspaceId, forked.id);
      } catch (err) {
        setStatus(`Fork failed: ${String(err)}`);
      }
    },
    [openSession, refreshSessions, sessionId, workspaceId],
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

  const lastCompactionBlock = useMemo(() => [...stream.messages]
    .reverse()
    .flatMap((message) => message.blocks)
    .find((block) => block.type === "compaction"), [stream.messages]);

  const estimatedUsedTokens = useMemo(() => stream.messages.reduce(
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
  ), [stream.messages]);

  const estimatedAttachmentTokens = useMemo(
    () => composerAttachments.reduce((sum, attachment) => sum + estimateTokens(attachment.content), 0),
    [composerAttachments],
  );
  const estimatedTotal = useMemo(
    () => estimatedUsedTokens + estimateTokens(composerText) + estimatedAttachmentTokens,
    [estimatedAttachmentTokens, estimatedUsedTokens, composerText],
  );

  useEffect(() => {
    const request = ++contextUsageRequestRef.current;
    let active = true;
    const isCurrent = () => active && request === contextUsageRequestRef.current;
    const fallback = () => {
      if (!isCurrent()) return;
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
      return () => {
        active = false;
      };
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
          if (!isCurrent()) return;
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
    return () => {
      active = false;
      window.clearTimeout(timeout);
    };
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

  const openSettings = useCallback(() => {
    settingsTriggerRef.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    setShowSettings(true);
  }, []);

  const closeSettings = useCallback(() => {
    setShowSettings(false);
    window.setTimeout(() => settingsTriggerRef.current?.focus(), 0);
    if (settings) {
      const selected = themeCatalog.find((theme) => theme.id === settings.general.theme) ?? themeCatalog[0];
      if (selected) applyTheme(selected, settings.general.theme_mode);
    }
  }, [settings, themeCatalog]);

  const handleProviderChange = useCallback((id: string) => {
    setProviderId(id);
    setModel("");
    setModels([]);
    setContextWindow(null);
    void loadProviderModels(id, providers);
  }, [loadProviderModels, providers]);

  const handleSelectSession = useCallback(async (id: string) => {
    if (!workspaceId) return;
    activeRunRef.current += 1;
    resetSessionSearch();
    setApproval(null);
    setAskUser(null);
    try {
      await invoke("cancel_run");
      await openSession(workspaceId, id);
    } catch (error) {
      setStatus(`Could not select session: ${String(error)}`);
    }
  }, [openSession, resetSessionSearch, workspaceId]);

  const handlePickFiles = useCallback(async (query: string) => (
    workspaceId ? listFiles(workspaceId, query) : []
  ), [workspaceId]);

  const handleAttachFile = useCallback(async (path: string) => {
    if (!workspaceId) throw new Error("Select a workspace first");
    const content = await invoke<string>("read_attachment", { workspaceId, path });
    return makeAttachment(path, content);
  }, [workspaceId]);

  const handleLoadTree = useCallback(async (path: string) => {
    if (!workspaceId) throw new Error("Select a workspace first");
    return invoke<TreeEntry[]>("list_tree", { workspaceId, path });
  }, [workspaceId]);

  const handleEnqueue = useCallback((text: string, attachments: Attachment[]) => {
    void invoke("enqueue_message", { text, attachments }).catch((error) => {
      setStatus(`Could not queue message: ${String(error)}`);
    });
  }, []);

  const handleSteer = useCallback((text: string, attachments: Attachment[]) => {
    void invoke("steer_message", { text, attachments }).catch((error) => {
      setStatus(`Could not steer message: ${String(error)}`);
    });
  }, []);

  const handleDequeue = useCallback((index: number) => {
    void invoke("dequeue_message", { index }).catch((error) => {
      setStatus(`Could not cancel queued message: ${String(error)}`);
    });
  }, []);

  const closeDiff = useCallback(() => {
    diffRequestRef.current += 1;
    setDiffPath(null);
    setDiffText("");
  }, []);

  const answerApproval = useCallback(async (id: string, decision: "once" | "session" | "deny") => {
    setApprovalPending(true);
    try {
      await invoke("answer_approval", { id, decision });
      setApproval((current) => current?.id === id ? null : current);
    } catch (error) {
      setStatus(`Could not answer approval: ${String(error)}`);
    } finally {
      setApprovalPending(false);
    }
  }, []);

  const answerAskUser = useCallback(async (id: string, answer: string | null) => {
    setAskUserPending(true);
    try {
      await invoke("answer_ask_user", { id, answer });
      setAskUser((current) => current?.id === id ? null : current);
    } catch (error) {
      setStatus(`Could not answer question: ${String(error)}`);
    } finally {
      setAskUserPending(false);
    }
  }, []);

  const handleSettingsSaved = useCallback(() => {
    void (async () => {
      try {
        const [loadedProviders, loaded, themeView] = await Promise.all([
          listProviders(),
          getSettings(),
          listThemes().catch(() => null),
        ]);
        setProviders(loadedProviders);
        if (themeView) setThemeCatalog(themeView.themes);
        setSettings(loaded);
        const catalog = themeView?.themes ?? themeCatalog;
        const selected = catalog.find((theme) => theme.id === loaded.general.theme) ?? catalog[0];
        if (selected) applyTheme(selected, loaded.general.theme_mode);
        const target = loaded.general.default_provider ?? providerId;
        if (target) {
          setProviderId(target);
          void loadProviderModels(target, loadedProviders, loaded.general.default_model);
        }
      } catch (error) {
        setStatus(`Could not refresh settings: ${String(error)}`);
      }
    })();
  }, [loadProviderModels, providerId, themeCatalog]);

  return (
    <div className="flex h-dvh min-h-0 flex-col">
      <Header
        providers={providers}
        providerId={providerId}
        onProviderChange={handleProviderChange}
        modelsLoading={modelsLoading}
        inert={showSettings}
        models={models}
        model={model}
        onModelChange={setModel}
        thinking={thinking}
        onThinkingChange={setThinking}
        onUndo={() => void handleUndo()}
        undoDisabled={stream.running || !workspaceId || !sessionId}
        onOpenSettings={openSettings}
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
        <Suspense fallback={<div role="dialog" aria-modal="true" aria-label="Loading settings" className="p-4 text-sm">Loading settings…</div>}>
        <SettingsView
          onClose={closeSettings}
          onSaved={handleSettingsSaved}
          workspaceId={workspaceId}
        />
        </Suspense>
      )}
      <div
        className={showSettings ? "hidden" : "flex min-h-0 flex-1 overflow-hidden"}
        aria-hidden={showSettings || undefined}
        inert={showSettings}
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
          onSelectSession={(id) => void handleSelectSession(id)}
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
              workspaceId={workspaceId}
              load={handleLoadTree}
              edited={editedPaths}
              modified={modifiedPaths}
            />
          )}
          <GitSection
            status={gitState}
            loading={gitLoading}
            error={gitError}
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
              onClose={closeDiff}
              onToggleStaged={(staged) => void handleSelectDiffFile(diffPath, staged)}
            />
          )}
          <ProjectSummary content={projectContent} />
          <TodoPanel content={todoContent} />
          <div className="flex-1 overflow-hidden">
            {resumeAlerts.length > 0 && (
            <div role="alert" className="mx-4 mt-2 rounded border border-warning bg-warning-bg px-3 py-2 text-sm">
              {resumeAlerts.map((warning, index) => (
                <p key={index}>
                  {warning.kind === "version_changed" && (
                    <><code>{warning.tool}</code> was v{warning.was} when this session ran; it is now v{warning.now} — history shows what it did then.</>
                  )}
                  {warning.kind === "disabled" && <><code>{warning.tool}</code> is currently disabled.</>}
                  {warning.kind === "removed" && <><code>{warning.tool}</code> was removed.</>}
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
            <section role="alert" aria-label="Error" className="border-t border-danger bg-danger-bg px-4 py-2">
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
              pending={approvalPending}
              onAnswer={(id, decision) => void answerApproval(id, decision)}
            />
          )}
          <AskUserPanel
            prompt={askUser}
            pending={askUserPending}
            onAnswer={(id, answer) => void answerAskUser(id, answer)}
          />
          <Composer
            key={`${workspaceId ?? ""}:${sessionId ?? ""}`}
            defaultSteerMode={settings?.general.steer_default}
            running={stream.running}
            onSend={(text, attachments) => void handleSend(text, attachments)}
            onStop={() => void handleStop()}
            sendDisabled={!workspaceId || !sessionId || !providerId || !model}
            onEnqueue={handleEnqueue}
            onSteer={handleSteer}
            onDequeue={handleDequeue}
            onPickFiles={handlePickFiles}
            onAttachFile={handleAttachFile}
            onContextChange={handleContextChange}
          />
          <footer role="status" aria-live="polite" className="border-t border-line px-4 py-1 text-xs text-muted">
            {status}
            {session && ` · ${session.stats.turn_count} turns · ↑ ${session.stats.prompt_tokens} ↓ ${session.stats.completion_tokens} tokens`}
          </footer>
        </main>
      </div>
    </div>
  );
}
