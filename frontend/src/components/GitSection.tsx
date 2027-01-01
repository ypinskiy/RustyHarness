import type { RepoStatus } from "../lib/api";

interface GitSectionProps {
  status: RepoStatus | null;
  loading?: boolean;
  error?: string | null;
  selectedPath: string | null;
  onSelectFile: (path: string, staged: boolean) => void;
  onRefresh: () => void;
}

/** Sidebar Git section (PLAN §3.10): branch, ahead/behind,
 * and changed files grouped by state. */
export default function GitSection({
  status,
  loading = false,
  error = null,
  selectedPath,
  onSelectFile,
  onRefresh,
}: GitSectionProps) {
  if (loading) {
    return (
      <div role="status" className="border-t border-line px-3 py-2 text-sm text-muted">
        Loading Git status…
      </div>
    );
  }
  if (error) {
    return (
      <div className="border-t border-line px-3 py-2 text-sm">
        <p role="alert" className="text-danger">Git status unavailable: {error}</p>
        <button type="button" onClick={onRefresh} className="mt-1 rounded border border-line px-2 py-0.5 text-xs">
          Retry
        </button>
      </div>
    );
  }
  if (!status) {
    return (
      <div className="border-t border-line px-3 py-2 text-sm text-muted">
        Not a git repository
      </div>
    );
  }
  const groups: { label: string; staged: boolean; files: { path: string }[] }[] = [
    { label: "Staged", staged: true, files: status.staged },
    { label: "Unstaged", staged: false, files: status.unstaged },
    { label: "Untracked", staged: false, files: status.untracked },
  ];
  return (
    <div className="border-t border-line px-3 py-2 border-line">
      <div className="mb-1 flex items-center gap-2">
        <h2 className="text-sm font-semibold">Git</h2>
        <span className="font-mono text-sm">
          {status.branch ?? "detached"}
          {status.ahead > 0 && ` ↑${status.ahead}`}
          {status.behind > 0 && ` ↓${status.behind}`}
        </span>
        <button
          type="button"
          onClick={onRefresh}
          aria-label="Refresh git status"
          className="ml-auto rounded border border-line px-2 py-0.5 text-xs border-line"
        >
          Refresh
        </button>
      </div>
      {status.changed_count === 0 && <p className="text-sm text-muted">Working tree clean</p>}
      {groups.map(
        (group) =>
          group.files.length > 0 && (
            <div key={group.label} className="mb-1">
              <h3 className="text-xs font-semibold uppercase text-muted">{group.label}</h3>
              <ul className="virtualized-list">
                {group.files.map((file) => (
                  <li key={file.path}>
                    <button
                      type="button"
                      aria-current={selectedPath === file.path ? "true" : undefined}
                      onClick={() => onSelectFile(file.path, group.staged)}
                      className={`block w-full truncate px-2 py-0.5 text-left font-mono text-sm hover:bg-surface-2 ${
                        selectedPath === file.path ? "bg-surface-3" : ""
                      }`}
                    >
                      {file.path}
                    </button>
                  </li>
                ))}
              </ul>
            </div>
          ),
      )}
    </div>
  );
}
