import ContextMeter, { type ContextBreakdown } from "./ContextMeter";

export const THINKING_LEVELS = ["off", "low", "medium", "high", "max"] as const;

interface HeaderProps {
  providers: { id: string; name: string }[];
  providerId: string;
  onProviderChange: (id: string) => void;
  modelsLoading?: boolean;
  inert?: boolean;
  models: {
    id: string;
    context_window?: number | null;
    capabilities?: {
      supports_tools?: boolean | null;
      supports_reasoning?: boolean | null;
      supports_vision?: boolean | null;
    };
  }[];
  model: string;
  onModelChange: (id: string) => void;
  thinking: string;
  onThinkingChange: (level: string) => void;
  context: { used: number; total: number; estimated: boolean; breakdown: ContextBreakdown } | null;
  onUndo?: () => void;
  undoDisabled?: boolean;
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
  modelsLoading = false,
  inert = false,
  models,
  model,
  onModelChange,
  thinking,
  onThinkingChange,
  context,
  onUndo,
  undoDisabled = false,
  onOpenSettings,
  onCompact,
  compactDisabled,
  lastCompaction,
}: HeaderProps) {
  const selectedModel = models.find((entry) => entry.id === model);
  return (
    <header inert={inert} className="flex flex-wrap items-center gap-2 border-b border-line px-3 py-2">
      <h1 className="whitespace-nowrap text-lg font-semibold">RustyHarness</h1>
      {providers.length === 0 ? (
        <p role="status" className="whitespace-nowrap text-sm text-muted">
          No providers — add one in Settings.
        </p>
      ) : (
        <label className="flex items-center gap-1 whitespace-nowrap text-sm">
          Provider
          <select
            aria-label="Provider"
            value={providerId}
            onChange={(e) => onProviderChange(e.target.value)}
            className="rounded border border-line px-1 py-1 border-line bg-surface-1"
          >
            {providers.map((provider) => (
              <option key={provider.id} value={provider.id}>
                {provider.name}
              </option>
            ))}
          </select>
        </label>
      )}
      <label className="flex items-center gap-1 whitespace-nowrap text-sm">
        Model
        <select
          aria-label="Model"
          disabled={modelsLoading || models.length === 0}
          value={model}
          onChange={(e) => onModelChange(e.target.value)}
          className="rounded border border-line px-1 py-1 border-line bg-surface-1"
        >
          <option value="">(select a model)</option>
          {models.map((entry) => (
            <option key={entry.id} value={entry.id}>
              {entry.id}
            </option>
          ))}
        </select>
      </label>
      {selectedModel && (
        <div aria-label="Model capabilities" className="flex flex-wrap gap-1 text-xs text-muted">
          {selectedModel.context_window ? <span className="rounded bg-surface-2 px-1">{selectedModel.context_window} ctx</span> : null}
          {selectedModel.capabilities?.supports_tools === true && <span className="rounded bg-surface-2 px-1">tools</span>}
          {selectedModel.capabilities?.supports_reasoning === true && <span className="rounded bg-surface-2 px-1">reasoning</span>}
          {selectedModel.capabilities?.supports_reasoning === false && <span className="rounded bg-surface-2 px-1">no reasoning</span>}
          {selectedModel.capabilities?.supports_vision === true && <span className="rounded bg-surface-2 px-1">vision</span>}
        </div>
      )}
      <label className="flex items-center gap-1 whitespace-nowrap text-sm">
        Thinking
        <select
          aria-label="Thinking level"
          value={thinking}
          onChange={(e) => onThinkingChange(e.target.value)}
          className="rounded border border-line px-1 py-1 border-line bg-surface-1"
        >
          {THINKING_LEVELS.map((level) => (
            <option key={level} value={level}>
              {level}
            </option>
          ))}
        </select>
      </label>
      <div className="ml-auto flex flex-wrap items-center gap-2">
        {onUndo && (
          <button
            type="button"
            onClick={onUndo}
            disabled={undoDisabled}
            className="rounded border border-line px-2 py-1 text-sm border-line disabled:opacity-50"
          >
            Undo last turn
          </button>
        )}
        {onCompact && (
          <button
            type="button"
            onClick={onCompact}
            disabled={compactDisabled}
            className="rounded border border-line px-2 py-1 text-sm disabled:opacity-50 border-line"
          >
            Compact now
          </button>
        )}
        {lastCompaction && (
          <span className="text-xs text-muted" title="Last compaction">
            {lastCompaction}
          </span>
        )}
        {onOpenSettings && (
          <button
            type="button"
            onClick={onOpenSettings}
            className="rounded border border-line px-2 py-1 text-sm border-line"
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
