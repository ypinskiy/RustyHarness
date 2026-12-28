import { useState } from "react";

export interface ContextBreakdown {
  system: number;
  history: number;
  skills: number;
  attachments: number;
}

/** Header context meter (PLAN §3.21): `42k / 128k (33%)`,
 * `(est.)` when estimated, amber ≥75% / red ≥90%, breakdown
 * popover on click. */
export default function ContextMeter({
  used,
  total,
  estimated,
  breakdown,
}: {
  used: number;
  total: number;
  estimated: boolean;
  breakdown: ContextBreakdown;
}) {
  const [open, setOpen] = useState(false);
  const percent = total > 0 ? Math.min(100, Math.round((used / total) * 100)) : 0;
  const format = (n: number): string =>
    n >= 1000 ? `${(n / 1000).toFixed(n % 1000 === 0 ? 0 : 1)}k` : `${n}`;
  const color =
    percent >= 90 ? "text-red-600 dark:text-red-400" : percent >= 75 ? "text-amber-600 dark:text-amber-400" : "";
  return (
    <div className="relative">
      <button
        type="button"
        aria-label={`Context usage: ${format(used)} of ${format(total)} tokens (${percent} percent${estimated ? ", estimated" : ""})`}
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className={`rounded px-2 py-1 text-sm font-mono ${color}`}
      >
        {format(used)} / {format(total)} ({percent}%)
        {estimated && " (est.)"}
      </button>
      {open && (
        <div
          role="dialog"
          aria-label="Context breakdown"
          className="absolute right-0 top-full z-10 mt-1 w-56 rounded border border-neutral-300 bg-white p-3 text-sm shadow-lg dark:border-neutral-700 dark:bg-neutral-900"
        >
          <p className="mb-2 font-semibold">Context breakdown</p>
          <ul className="space-y-1">
            <li className="flex justify-between">
              <span>System prompt</span>
              <span className="font-mono">{format(breakdown.system)}</span>
            </li>
            <li className="flex justify-between">
              <span>History</span>
              <span className="font-mono">{format(breakdown.history)}</span>
            </li>
            <li className="flex justify-between">
              <span>Skills &amp; context</span>
              <span className="font-mono">{format(breakdown.skills)}</span>
            </li>
            <li className="flex justify-between">
              <span>Attachments</span>
              <span className="font-mono">{format(breakdown.attachments)}</span>
            </li>
          </ul>
        </div>
      )}
    </div>
  );
}
