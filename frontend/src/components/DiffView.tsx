/** Unified diff viewer (PLAN §3.7/Phase 8): +/-/context
 * highlighting and a staged/unstaged toggle. */
export default function DiffView({
  path,
  diff,
  staged,
  onToggleStaged,
}: {
  path: string;
  diff: string;
  staged: boolean;
  onToggleStaged: (staged: boolean) => void;
}) {
  return (
    <section aria-label={`Diff for ${path}`} className="border-t border-neutral-300 px-4 py-3 dark:border-neutral-700">
      <div className="mb-2 flex items-center gap-2">
        <h2 className="font-mono text-sm font-semibold">{path}</h2>
        <div role="group" aria-label="Staged or unstaged" className="ml-auto flex gap-1">
          <button
            type="button"
            aria-pressed={!staged}
            onClick={() => onToggleStaged(false)}
            className="rounded border border-neutral-300 px-2 py-0.5 text-xs dark:border-neutral-700"
          >
            Unstaged
          </button>
          <button
            type="button"
            aria-pressed={staged}
            onClick={() => onToggleStaged(true)}
            className="rounded border border-neutral-300 px-2 py-0.5 text-xs dark:border-neutral-700"
          >
            Staged
          </button>
        </div>
      </div>
      <pre className="max-h-96 overflow-auto rounded bg-neutral-100 p-3 font-mono text-xs dark:bg-neutral-900">
        {diff.split("\n").map((line, index) => (
          <span
            key={index}
            className={
              line.startsWith("+") && !line.startsWith("+++")
                ? "block bg-green-100 dark:bg-green-950"
                : line.startsWith("-") && !line.startsWith("---")
                  ? "block bg-red-100 dark:bg-red-950"
                  : line.startsWith("@@")
                    ? "block font-semibold text-blue-700 dark:text-blue-300"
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
