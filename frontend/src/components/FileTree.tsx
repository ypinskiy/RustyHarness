import { useEffect, useState } from "react";

export interface TreeEntry {
  name: string;
  path: string;
  is_dir: boolean;
}

const COLLAPSE_KEY = "rustyharness.file-tree.collapsed";

function loadCollapsed(): Set<string> {
  try {
    return new Set(JSON.parse(localStorage.getItem(COLLAPSE_KEY) ?? "[]") as string[]);
  } catch {
    return new Set();
  }
}

function saveCollapsed(set: Set<string>): void {
  try {
    localStorage.setItem(COLLAPSE_KEY, JSON.stringify([...set]));
  } catch {
    // Storage unavailable (e.g. tests): collapse state is session-only.
  }
}

/** Lazy, expandable sidebar file tree (PLAN §3.28). Directories
 * load on first expansion; collapse state persists. */
export default function FileTree({
  load,
  edited = new Set<string>(),
  modified = new Set<string>(),
}: {
  load: (path: string) => Promise<TreeEntry[]>;
  /** Paths the session's agent edited (Phase 8 marks). */
  edited?: Set<string>;
  /** Paths modified per git status. */
  modified?: Set<string>;
}) {
  const [root, setRoot] = useState<TreeEntry[]>([]);
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());
  const [collapsed, setCollapsed] = useState<Set<string>>(() => loadCollapsed());
  const [children, setChildren] = useState<Record<string, TreeEntry[]>>({});
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setError(null);
    void load("")
      .then(setRoot)
      .catch((reason) => setError(String(reason)));
  }, []);

  const toggle = (entry: TreeEntry): void => {
    if (expanded.has(entry.path)) {
      setExpanded((current) => {
        const next = new Set(current);
        next.delete(entry.path);
        return next;
      });
      setCollapsed((current) => {
        const next = new Set(current);
        next.add(entry.path);
        saveCollapsed(next);
        return next;
      });
      return;
    }
    if (!(entry.path in children)) {
      void load(entry.path)
        .then((loaded) => {
          setChildren((current) => ({ ...current, [entry.path]: loaded }));
          setError(null);
        })
        .catch((reason) => setError(String(reason)));
    }
    setExpanded((current) => new Set(current).add(entry.path));
    setCollapsed((current) => {
      const next = new Set(current);
      next.delete(entry.path);
      saveCollapsed(next);
      return next;
    });
  };

  const renderEntries = (entries: TreeEntry[], depth: number): React.JSX.Element[] =>
    entries.map((entry) => {
      const isOpen = expanded.has(entry.path) && !collapsed.has(entry.path);
      return (
        <li key={entry.path}>
          {entry.is_dir ? (
            <button
              type="button"
              aria-expanded={isOpen}
              onClick={() => toggle(entry)}
              className="block w-full truncate px-2 py-0.5 text-left text-sm hover:bg-surface-2"
              style={{ paddingLeft: `${depth * 12 + 8}px` }}
            >
              {isOpen ? "▾" : "▸"} {entry.name}
            </button>
          ) : (
            <span
              className="block truncate px-2 py-0.5 text-sm"
              style={{ paddingLeft: `${depth * 12 + 20}px` }}
            >
              {edited.has(entry.path) && (
                <span title="Edited by agent this session" className="mr-1 text-info">
                  ●
                </span>
              )}
              {modified.has(entry.path) && !edited.has(entry.path) && (
                <span title="Modified (git)" className="mr-1 text-warning">
                  ●
                </span>
              )}
              {entry.name}
            </span>
          )}
          {entry.is_dir && isOpen && children[entry.path] && (
            <ul>{renderEntries(children[entry.path], depth + 1)}</ul>
          )}
        </li>
      );
    });

  return (
    <div className="border-t border-line px-2 py-2 border-line">
      <h2 className="mb-1 px-1 text-sm font-semibold">Files</h2>
      {error && <p role="alert" className="px-1 text-xs text-danger">{error}</p>}
      <ul>{renderEntries(root, 0)}</ul>
    </div>
  );
}
