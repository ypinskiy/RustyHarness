import type { RepoStatus } from "../lib/api";

interface GitSectionProps {
  status: RepoStatus | null;
  selectedPath: string | null;
  onSelectFile: (path: string) => void;
  onRefresh: () => void;
}

/** Sidebar Git section (PLAN §3.10): branch, ahead/behind,
 * and changed files grouped by state. */
export default function GitSection({
  status,
  selectedPath,
  onSelectFile,
  onRefresh,
}: GitSectionProps) {
  if (!status) {
    return (
      <div className="border-t border-neutral-300 px-3 py-2 text-sm text-neutral-500 dark:border-neutral-700">
        Not a git repository
      </div>
    );
  }
  const groups: { label: string; files: { path: string }[] }[] = [
    { label: "Staged", files: status.staged },
    { label: "Unstaged", files: status.unstaged },
    { label: "Untracked", files: status.untracked },
  ];
  return (
    <div className="border-t border-neutral-300 px-3 py-2 dark:border-neutral-700">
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
          className="ml-auto rounded border border-neutral-300 px-2 py-0.5 text-xs dark:border-neutral-700"
        >
          Refresh
        </button>
      </div>
      {status.changed_count === 0 && <p className="text-sm text-neutral-500">Working tree clean</p>}
      {groups.map(
        (group) =>
          group.files.length > 0 && (
            <div key={group.label} className="mb-1">
              <h3 className="text-xs font-semibold uppercase text-neutral-500">{group.label}</h3>
              <ul>
                {group.files.map((file) => (
                  <li key={file.path}>
                    <button
                      type="button"
                      aria-current={selectedPath === file.path ? "true" : undefined}
                      onClick={() => onSelectFile(file.path)}
                      className={`block w-full truncate px-2 py-0.5 text-left font-mono text-sm hover:bg-neutral-100 dark:hover:bg-neutral-800 ${
                        selectedPath === file.path ? "bg-neutral-200 dark:bg-neutral-700" : ""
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
