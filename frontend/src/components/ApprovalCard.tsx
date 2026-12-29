import { useEffect, useState } from "react";
import Elapsed from "./Elapsed";

export interface ApprovalPrompt {
  id: string;
  tool: string;
  args: unknown;
  side_effects: string;
}

/** Approval as a collapsed card (PLAN §3.20, ADR 0014): name,
 * one-line summary, tier, and Approve/Deny buttons; expanded
 * view shows the exact argument JSON. Pending cards show
 * elapsed waiting time. */
export default function ApprovalCard({
  prompt,
  onAnswer,
}: {
  prompt: ApprovalPrompt;
  onAnswer: (id: string, decision: "once" | "session" | "deny") => void;
}) {
  const [open, setOpen] = useState(false);
  const [requestedAt] = useState(() => new Date().toISOString());
  useEffect(() => {
    // Reset per new prompt.
    setOpen(false);
  }, [prompt.id]);
  return (
    <section
      aria-label="Approval needed"
      className="border-t border-amber-400 bg-amber-50 px-4 py-3 dark:bg-amber-950"
    >
      <details open={open} onToggle={(e) => setOpen((e.target as HTMLDetailsElement).open)}>
        <summary aria-label="Toggle approval details" className="cursor-pointer">
          <strong>{prompt.tool}</strong> ({prompt.side_effects}) — approve?
          <Elapsed startedAt={requestedAt} liveLabel="Waiting" />
        </summary>
        <pre className="mt-2 overflow-auto text-xs">{JSON.stringify(prompt.args, null, 2)}</pre>
      </details>
      <div className="mt-2 flex gap-2">
        <button
          type="button"
          onClick={() => onAnswer(prompt.id, "once")}
          className="rounded bg-blue-600 px-3 py-1 text-sm font-semibold text-white"
        >
          Allow once
        </button>
        <button
          type="button"
          onClick={() => onAnswer(prompt.id, "session")}
          className="rounded border border-neutral-400 px-3 py-1 text-sm"
        >
          Allow for session
        </button>
        <button
          type="button"
          onClick={() => onAnswer(prompt.id, "deny")}
          className="rounded border border-neutral-400 px-3 py-1 text-sm"
        >
          Deny
        </button>
      </div>
    </section>
  );
}
