import { useEffect, useState } from "react";
import { formatElapsed } from "../lib/time";

const listeners = new Set<() => void>();
let clockTimer: ReturnType<typeof setInterval> | null = null;

function subscribeToClock(listener: () => void): () => void {
  listeners.add(listener);
  listener();
  if (clockTimer === null) {
    clockTimer = setInterval(() => {
      listeners.forEach((entry) => entry());
    }, 200);
  }
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0 && clockTimer !== null) {
      clearInterval(clockTimer);
      clockTimer = null;
    }
  };
}

/** Elapsed time under an action (PLAN §3.15). All live labels share one
 * ~200 ms clock; finished labels use the persisted duration and do not
 * subscribe to the clock. */
export default function Elapsed({
  startedAt,
  durationMs,
  liveLabel,
}: {
  startedAt?: string | null;
  durationMs?: number | null;
  liveLabel?: string;
}) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (durationMs != null || !startedAt) return;
    return subscribeToClock(() => setNow(Date.now()));
  }, [durationMs, startedAt]);

  if (durationMs != null) {
    return <span className="block text-xs text-muted">Took {formatElapsed(durationMs)}</span>;
  }
  if (!startedAt) return null;
  const elapsed = Math.max(0, now - Date.parse(startedAt));
  return (
    <span className="block text-xs text-muted">
      {liveLabel ? `${liveLabel} ${formatElapsed(elapsed)}` : formatElapsed(elapsed)}
    </span>
  );
}
