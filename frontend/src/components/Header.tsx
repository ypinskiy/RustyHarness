import ContextMeter, { type ContextBreakdown } from "./ContextMeter";

export const THINKING_LEVELS = ["off", "low", "medium", "high", "max"] as const;

interface HeaderProps {
  providers: { id: string; name: string }[];
  providerId: string;
  onProviderChange: (id: string) => void;
  models: { id: string; name: string }[];
  model: string;
  onModelChange: (id: string) => void;
  thinking: string;
  onThinkingChange: (level: string) => void;
  context: { used: number; total: number; estimated: boolean; breakdown: ContextBreakdown } | null;
  onUndo?: () => void;
  onOpenSettings?: () => void;
  onCompact?: () => void;
  compactDisabled?: boolean;
  lastCompaction?: string | null;
}

/** Header with provider/model/thinking pickers and the
 * context meter (PLAN Â§6). Switching applies next turn only. */
export default function Header({
  providers,
  providerId,
  onProviderChange,
  models,
  model,
  onModelChange,
  thinking,
  onThinkingChange,
  context,
  onUndo,
  onOpenSettings,
  onCompact,
  compactDisabled,
  lastCompaction,
}: HeaderProps) {
  return (
    <header className="flex items-center gap-3 border-b border-neutral-300 px-4 py-2 dark:border-neutral-700">
      <h1 className="text-lg font-semibold">RustyHarness</h1>
      {providers.length === 0 ? (
        <p role="status" className="text-sm text-neutral-500">
          No providers — add one in Settings.
        </p>
      ) : (
        <label className="flex items-center gap-1 text-sm">
          Provider
          <select
            aria-label="Provider"
            value={providerId}
            onChange={(e) => onProviderChange(e.target.value)}
            className="rounded border border-neutral-300 px-1 py-1 dark:border-neutral-700 dark:bg-neutral-900"
          >
            {providers.map((provider) => (
              <option key={provider.id} value={provider.id}>
                {provider.name}
              </option>
            ))}
          </select>
        </label>
      )}
      <label className="flex items-center gap-1 text-sm">
        Model
        <select
          aria-label="Model"
          value={model}
          onChange={(e) => onModelChange(e.target.value)}
          className="rounded border border-neutral-300 px-1 py-1 dark:border-neutral-700 dark:bg-neutral-900"
        >
          {models.map((entry) => (
            <option key={entry.id} value={entry.id}>
              {entry.name}
            </option>
          ))}
        </select>
      </label>
      <label className="flex items-center gap-1 text-sm">
        Thinking
        <select
          aria-label="Thinking level"
          value={thinking}
          onChange={(e) => onThinkingChange(e.target.value)}
          className="rounded border border-neutral-300 px-1 py-1 dark:border-neutral-700 dark:bg-neutral-900"
        >
          {THINKING_LEVELS.map((level) => (
            <option key={level} value={level}>
              {level}
            </option>
          ))}
        </select>
      </label>
      <div className="ml-auto flex items-center gap-2">
        {onUndo && (
          <button
            type="button"
            onClick={onUndo}
            className="rounded border border-neutral-300 px-2 py-1 text-sm dark:border-neutral-700"
          >
            Undo last turn
          </button>
        )}
        {onCompact && (
          <button
            type="button"
            onClick={onCompact}
            disabled={compactDisabled}
            className="rounded border border-neutral-300 px-2 py-1 text-sm disabled:opacity-50 dark:border-neutral-700"
          >
            Compact now
          </button>
        )}
        {lastCompaction && (
          <span className="text-xs text-neutral-500" title="Last compaction">
            {lastCompaction}
          </span>
        )}
        {onOpenSettings && (
          <button
            type="button"
            onClick={onOpenSettings}
            className="rounded border border-neutral-300 px-2 py-1 text-sm dark:border-neutral-700"
          >
            Settings
          </button>
        )}
        {context && (
          <ContextMeter
            used={context.used}
            total={context.total}
            estimated={context.estimated}
            breakdown={context.breakdown}
          />
        )}
      </div>
    </header>
  );
}
