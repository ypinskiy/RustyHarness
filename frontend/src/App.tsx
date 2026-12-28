import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { describeHealth, type HealthCheck } from "./lib/health";

type Status = { state: "loading" } | { state: "ok"; health: HealthCheck } | { state: "browser" } | { state: "error"; message: string };

/** Phase 1 placeholder UI: proves the Tauri invoke round-trip. */
export default function App(): React.JSX.Element {
  const [status, setStatus] = useState<Status>({ state: "loading" });

  useEffect(() => {
    if (!("__TAURI_INTERNALS__" in window)) {
      setStatus({ state: "browser" });
      return;
    }
    invoke<HealthCheck>("health_check")
      .then((health) => setStatus({ state: "ok", health }))
      .catch((err: unknown) =>
        setStatus({ state: "error", message: err instanceof Error ? err.message : String(err) }),
      );
  }, []);

  return (
    <main className="mx-auto max-w-2xl px-6 py-16">
      <h1 className="text-3xl font-semibold">RustyHarness</h1>
      <p className="mt-2 text-neutral-600 dark:text-neutral-400">
        Phase 1 skeleton — sidebar, chat, and settings arrive in later phases.
      </p>
      <p className="mt-6 rounded-lg border border-neutral-300 px-4 py-3 dark:border-neutral-700" aria-live="polite">
        {status.state === "loading" && "Checking backend…"}
        {status.state === "ok" && describeHealth(status.health)}
        {status.state === "browser" &&
          "Running in a browser — the Rust backend is only reachable inside the Tauri app."}
        {status.state === "error" && `Backend check failed: ${status.message}`}
      </p>
    </main>
  );
}
