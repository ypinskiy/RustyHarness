import { useEffect, useId, useRef, useState } from "react";

export interface ContextBreakdown {
  system: number | null;
  history: number | null;
  skills: number | null;
  attachments: number | null;
}

/** Header context meter with an accessible, dismissible breakdown. */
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
  const buttonRef = useRef<HTMLButtonElement>(null);
  const popoverRef = useRef<HTMLDivElement>(null);
  const popoverId = useId();
  const percent = total > 0 ? Math.min(100, Math.round((used / total) * 100)) : 0;
  const format = (n: number): string =>
    n >= 1000 ? `${(n / 1000).toFixed(n % 1000 === 0 ? 0 : 1)}k` : `${n}`;
  const formatBreakdown = (n: number | null): string => (n === null ? "—" : format(n));
  const color = percent >= 90 ? "text-danger" : percent >= 75 ? "text-warning " : "";

  useEffect(() => {
    if (!open) return;
    popoverRef.current?.focus();
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setOpen(false);
        buttonRef.current?.focus();
      }
    };
    const onPointerDown = (event: MouseEvent) => {
      const target = event.target as Node;
      if (
        !popoverRef.current?.contains(target) &&
        !buttonRef.current?.contains(target)
      ) {
        setOpen(false);
      }
    };
    document.addEventListener("keydown", onKeyDown);
    document.addEventListener("mousedown", onPointerDown);
    return () => {
      document.removeEventListener("keydown", onKeyDown);
      document.removeEventListener("mousedown", onPointerDown);
    };
  }, [open]);

  return (
    <div className="relative">
      <button
        ref={buttonRef}
        type="button"
        aria-label={`Context usage: ${format(used)} of ${format(total)} tokens (${percent} percent${estimated ? ", estimated" : ""})`}
        aria-expanded={open}
        aria-controls={open ? popoverId : undefined}
        onClick={() => setOpen(!open)}
        className={`rounded px-2 py-1 text-sm font-mono ${color}`}
      >
        {format(used)} / {format(total)} ({percent}%)
        {estimated && " (est.)"}
      </button>
      {open && (
        <div
          ref={popoverRef}
          id={popoverId}
          role="dialog"
          aria-label="Context breakdown"
          tabIndex={-1}
          className="absolute right-0 top-full z-10 mt-1 w-56 rounded border border-line bg-white p-3 text-sm shadow-lg border-line bg-surface-1"
        >
          <p className="mb-2 font-semibold">Context breakdown</p>
          <ul className="space-y-1">
            <li className="flex justify-between">
              <span>System prompt</span>
              <span className="font-mono">{formatBreakdown(breakdown.system)}</span>
            </li>
            <li className="flex justify-between">
              <span>History</span>
              <span className="font-mono">{formatBreakdown(breakdown.history)}</span>
            </li>
            <li className="flex justify-between">
              <span>Skills &amp; context</span>
              <span className="font-mono">{formatBreakdown(breakdown.skills)}</span>
            </li>
            <li className="flex justify-between">
              <span>Attachments</span>
              <span className="font-mono">{formatBreakdown(breakdown.attachments)}</span>
            </li>
          </ul>
        </div>
      )}
    </div>
  );
}
