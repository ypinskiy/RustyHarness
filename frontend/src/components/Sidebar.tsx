import type { SessionView, Workspace } from "../lib/api";

interface SidebarProps {
  children?: React.ReactNode;
  stats?: string;
  workspaces: Workspace[];
  selectedWorkspaceId: string | null;
  sessions: SessionView[];
  selectedSessionId: string | null;
  onSelectWorkspace: (id: string) => void;
  onAddWorkspace: () => void;
  onNewSession: () => void;
  onSelectSession: (id: string) => void;
  onDeleteSession: (id: string) => void;
  onRenameWorkspace: (id: string, name: string) => void;
  onRenameSession: (id: string, title: string) => void;
  onSearchSessions: (query: string) => void;
  onImportSession: (json: string) => void;
  searchQuery: string;
}

/** Workspace + session sidebar (PLAN §6). */
export default function Sidebar({
  children,
  stats,
  workspaces,
  selectedWorkspaceId,
  sessions,
  selectedSessionId,
  onSelectWorkspace,
  onAddWorkspace,
  onNewSession,
  onSelectSession,
  onDeleteSession,
  onRenameWorkspace,
  onRenameSession,
  onSearchSessions,
  onImportSession,
  searchQuery,
}: SidebarProps) {
  return (
    <nav aria-label="Workspaces and sessions" className="flex min-h-0 w-48 shrink-0 flex-col border-r border-line sm:w-56 md:w-64">
      <div className="flex items-center justify-between border-b border-line px-3 py-2 border-line">
        <h2 className="text-sm font-semibold">Workspaces</h2>
        <button
          type="button"
          onClick={onAddWorkspace}
          aria-label="Add workspace"
          className="rounded border border-line px-2 py-0.5 text-sm border-line"
        >
          +
        </button>
      </div>
      {workspaces.length === 0 && (
        <p className="px-3 py-2 text-sm text-muted">No workspaces yet — add a folder.</p>
      )}
      <ul className="max-h-48 overflow-auto">
        {workspaces.map((workspace) => (
          <li key={workspace.id} className="group flex items-center">
            <button
              type="button"
              aria-current={selectedWorkspaceId === workspace.id ? "true" : undefined}
              onClick={() => onSelectWorkspace(workspace.id)}
              className={`min-w-0 flex-1 truncate px-3 py-1.5 text-left text-sm hover:bg-surface-2 ${
                selectedWorkspaceId === workspace.id ? "bg-surface-3 font-semibold" : ""
              }`}
            >
              {workspace.name}
            </button>
            <button
              type="button"
              aria-label={`Rename workspace ${workspace.name}`}
              onClick={() => {
                const name = window.prompt("Workspace name", workspace.name);
                if (name?.trim()) onRenameWorkspace(workspace.id, name.trim());
              }}
              className="px-2 text-xs text-muted hover:text-accent"
            >
              Rename
            </button>
          </li>
        ))}
      </ul>
      <div className="flex items-center justify-between border-y border-line px-3 py-2 border-line">
        <h2 className="text-sm font-semibold">Sessions</h2>
        <input
          type="search"
          aria-label="Search sessions"
          value={searchQuery}
          onChange={(event) => onSearchSessions(event.target.value)}
          placeholder="Search…"
          className="mx-2 min-w-0 flex-1 rounded border border-line bg-surface-1 px-2 py-1 text-xs"
        />
        <label className="mr-2 cursor-pointer text-xs text-muted" title="Import a JSON session export">
          Import
          <input
            type="file"
            accept=".json,application/json"
            aria-label="Import session"
            className="sr-only"
            onChange={async (event) => {
              const file = event.target.files?.[0];
              if (file) onImportSession(await file.text());
              event.target.value = "";
            }}
          />
        </label>
        <button
          type="button"
          onClick={onNewSession}
          aria-label="New session"
          className="rounded border border-line px-2 py-0.5 text-sm border-line"
        >
          +
        </button>
      </div>
      {sessions.length === 0 && (
        <p className="px-3 py-2 text-sm text-muted">No sessions yet — start one.</p>
      )}
      <ul className="flex-1 overflow-auto">
        {sessions.map((session) => (
          <li key={session.id} className="group flex items-center">
            <button
              type="button"
              aria-current={selectedSessionId === session.id ? "true" : undefined}
              onClick={() => onSelectSession(session.id)}
              className={`min-w-0 flex-1 truncate px-3 py-1.5 text-left text-sm hover:bg-surface-2 ${
                selectedSessionId === session.id ? "bg-surface-3 font-semibold" : ""
              }`}
            >
              {session.title}
            </button>
            <button
              type="button"
              aria-label={`Rename session ${session.title}`}
              onClick={() => {
                const title = window.prompt("Session title", session.title);
                if (title?.trim()) onRenameSession(session.id, title.trim());
              }}
              className="px-2 text-xs text-muted hover:text-accent"
            >
              Rename
            </button>
            <button
              type="button"
              aria-label={`Delete session ${session.title}`}
              onClick={() => {
                if (window.confirm(`Delete session “${session.title}”? This cannot be undone.`)) {
                  onDeleteSession(session.id);
                }
              }}
              className="px-2 text-muted hover:text-danger"
            >
              ×
            </button>
          </li>
        ))}
      </ul>
      {children}
      {stats && (
        <p className="border-t border-line px-3 py-2 text-xs text-muted">
          {stats}
        </p>
      )}
    </nav>
  );
}
