import { useEffect, useRef, useState } from "react";

export interface TreeEntry {
  name: string;
  path: string;
  is_dir: boolean;
}

const COLLAPSE_KEY = "rustyharness.file-tree.collapsed";
const EXPAND_KEY = "rustyharness.file-tree.expanded";

function readSet(key: string): Set<string> {
  try {
    return new Set(JSON.parse(localStorage.getItem(key) ?? "[]") as string[]);
  } catch {
    return new Set();
  }
}

function writeSet(key: string, value: Set<string>): void {
  try {
    localStorage.setItem(key, JSON.stringify([...value]));
  } catch {
    // Storage can be unavailable in privacy modes and tests.
  }
}

/** Lazy, expandable sidebar file tree (PLAN §3.28). Expansion state is
 * persisted per workspace and restored directories are loaded on demand. */
export default function FileTree({
  load,
  workspaceId,
  edited = new Set<string>(),
  modified = new Set<string>(),
}: {
  load: (path: string) => Promise<TreeEntry[]>;
  workspaceId?: string;
  /** Paths the session's agent edited (Phase 8 marks). */
  edited?: Set<string>;
  /** Paths modified per git status. */
  modified?: Set<string>;
}) {
  const collapseKey = workspaceId ? `${COLLAPSE_KEY}.${workspaceId}` : COLLAPSE_KEY;
  const expandKey = workspaceId ? `${EXPAND_KEY}.${workspaceId}` : EXPAND_KEY;
  const [root, setRoot] = useState<TreeEntry[]>([]);
  const [expanded, setExpanded] = useState<Set<string>>(() => readSet(expandKey));
  const [collapsed, setCollapsed] = useState<Set<string>>(() => readSet(collapseKey));
  const [children, setChildren] = useState<Record<string, TreeEntry[]>>({});
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const loadRef = useRef(load);
  loadRef.current = load;

  useEffect(() => {
    let cancelled = false;
    setRoot([]);
    setChildren({});
    setExpanded(readSet(expandKey));
    setCollapsed(readSet(collapseKey));
    setError(null);
    setLoading(true);
    void loadRef.current("")
      .then((entries) => {
        if (!cancelled) setRoot(entries);
      })
      .catch((reason) => {
        if (!cancelled) setError(String(reason));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [collapseKey, expandKey]);

  // Restored expansion state needs its children fetched just like a
  // directory opened by the user. Missing directories are loaded once;
  // failures remain visible without causing a render loop.
  useEffect(() => {
    const missing = [...expanded].filter(
      (path) => !collapsed.has(path) && !(path in children),
    );
    if (missing.length === 0) return;
    let cancelled = false;
    void Promise.all(missing.map(async (path) => {
      try {
        const loaded = await loadRef.current(path);
        if (!cancelled) {
          setChildren((current) => ({ ...current, [path]: loaded }));
          setError(null);
        }
      } catch (reason) {
        if (!cancelled) setError(String(reason));
      }
    }));
    return () => {
      cancelled = true;
    };
  }, [children, collapsed, expanded, workspaceId]);

  const toggle = (entry: TreeEntry): void => {
    if (expanded.has(entry.path)) {
      setExpanded((current) => {
        const next = new Set(current);
        next.delete(entry.path);
        writeSet(expandKey, next);
        return next;
      });
      setCollapsed((current) => {
        const next = new Set(current);
        next.add(entry.path);
        writeSet(collapseKey, next);
        return next;
      });
      return;
    }
    setExpanded((current) => {
      const next = new Set(current).add(entry.path);
      writeSet(expandKey, next);
      return next;
    });
    setCollapsed((current) => {
      const next = new Set(current);
      next.delete(entry.path);
      writeSet(collapseKey, next);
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
                <span className="mr-1 text-info" title="Edited by agent this session">
                  <span aria-hidden="true">●</span>
                  <span className="sr-only">Edited by agent this session</span>
                </span>
              )}
              {modified.has(entry.path) && !edited.has(entry.path) && (
                <span className="mr-1 text-warning" title="Modified (git)">
                  <span aria-hidden="true">●</span>
                  <span className="sr-only">Modified in git</span>
                </span>
              )}
              {entry.name}
            </span>
          )}
          {entry.is_dir && isOpen && children[entry.path] && (
            <ul className="virtualized-list">{renderEntries(children[entry.path], depth + 1)}</ul>
          )}
        </li>
      );
    });

  return (
    <div className="border-t border-line px-2 py-2">
      <h2 className="mb-1 px-1 text-sm font-semibold">Files</h2>
      {error && <p role="alert" className="px-1 text-xs text-danger">{error}</p>}
      {loading && <p role="status" className="px-1 text-xs text-muted">Loading files…</p>}
      {!loading && root.length === 0 && !error && <p className="px-1 text-xs text-muted">No files found.</p>}
      <ul className="virtualized-list">{renderEntries(root, 0)}</ul>
    </div>
  );
}
