import { useEffect, useState } from "react";
import Elapsed from "./Elapsed";

export interface ApprovalPrompt {
  id: string;
  tool: string;
  args: unknown;
  side_effects: string;
  diff?: string | null;
}

/** Approval as a collapsed card (PLAN §3.20, ADR 0014): name,
 * one-line summary, tier, and Approve/Deny buttons; expanded
 * view shows the exact argument JSON. Pending cards show
 * elapsed waiting time. */
export default function ApprovalCard({
  prompt,
  onAnswer,
  pending = false,
}: {
  prompt: ApprovalPrompt;
  onAnswer: (id: string, decision: "once" | "session" | "deny") => void;
  pending?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const [requestedAt, setRequestedAt] = useState(() => new Date().toISOString());
  useEffect(() => {
    // Reset per new prompt.
    setOpen(false);
    setRequestedAt(new Date().toISOString());
  }, [prompt.id]);
  return (
    <section
      aria-label="Approval needed"
      aria-busy={pending}
      className="border-t border-warning bg-warning-bg px-4 py-3"
    >
      <details open={open} onToggle={(e) => setOpen((e.target as HTMLDetailsElement).open)}>
        <summary aria-label="Toggle approval details" className="cursor-pointer">
          <strong>{prompt.tool}</strong> ({prompt.side_effects}) — approve?
          <Elapsed startedAt={requestedAt} liveLabel="Waiting" />
        </summary>
        {prompt.diff && (
          <div className="mt-2">
            <p className="text-xs font-semibold">Proposed diff</p>
            <pre className="mt-1 max-h-64 overflow-auto rounded bg-surface-2 p-2 text-xs">{prompt.diff}</pre>
          </div>
        )}
        <pre className="mt-2 overflow-auto text-xs">{JSON.stringify(prompt.args, null, 2)}</pre>
      </details>
      <div className="mt-2 flex gap-2">
        <button
          type="button"
          disabled={pending}
          onClick={() => onAnswer(prompt.id, "once")}
          className="rounded bg-info px-3 py-1 text-sm font-semibold text-on-accent disabled:opacity-50"
        >
          Allow once
        </button>
        <button
          type="button"
          disabled={pending}
          onClick={() => onAnswer(prompt.id, "session")}
          className="rounded border border-line px-3 py-1 text-sm disabled:opacity-50"
        >
          Allow for session
        </button>
        <button
          type="button"
          disabled={pending}
          onClick={() => onAnswer(prompt.id, "deny")}
          className="rounded border border-line px-3 py-1 text-sm disabled:opacity-50"
        >
          Deny
        </button>
      </div>
    </section>
  );
}
