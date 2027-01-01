import { useMemo } from "react";

/** Unified diff viewer (PLAN §3.7/Phase 8): +/-/context
 * highlighting and a staged/unstaged toggle. */
export default function DiffView({
  path,
  diff,
  staged,
  onToggleStaged,
  onClose,
}: {
  path: string;
  diff: string;
  staged: boolean;
  onToggleStaged: (staged: boolean) => void;
  onClose?: () => void;
}) {
  const lines = useMemo(() => diff.split("\n"), [diff]);
  return (
    <section aria-label={`Diff for ${path}`} className="border-t border-line px-4 py-3 border-line">
      <div className="mb-2 flex items-center gap-2">
        <h2 className="font-mono text-sm font-semibold">{path}</h2>
        <div role="group" aria-label="Staged or unstaged" className="ml-auto flex gap-1">
          <button
            type="button"
            aria-pressed={!staged}
            onClick={() => onToggleStaged(false)}
            className="rounded border border-line px-2 py-0.5 text-xs border-line"
          >
            Unstaged
          </button>
          <button
            type="button"
            aria-pressed={staged}
            onClick={() => onToggleStaged(true)}
            className="rounded border border-line px-2 py-0.5 text-xs border-line"
          >
            Staged
          </button>
        </div>
        {onClose && (
          <button
            type="button"
            aria-label="Close diff"
            onClick={onClose}
            className="rounded border border-line px-2 py-0.5 text-xs"
          >
            Close
          </button>
        )}
      </div>
      <pre className="virtualized-diff max-h-96 overflow-auto rounded bg-surface-2 p-3 font-mono text-xs">
        {lines.map((line, index) => (
          <span
            key={index}
            className={
              line.startsWith("+") && !line.startsWith("+++")
                ? "block bg-success-bg"
                : line.startsWith("-") && !line.startsWith("---")
                  ? "block bg-danger-bg"
                  : line.startsWith("@@")
                    ? "block font-semibold text-info"
                    : "block"
            }
          >
            {line || " "}
          </span>
        ))}
      </pre>
    </section>
  );
}
