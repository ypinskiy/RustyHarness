import { useEffect, useRef, useState } from "react";
import {
  binaryRefusal,
  estimateTokens,
  makeAttachment,
  overBudget,
  rankFiles,
  type Attachment,
} from "../lib/attachments";
import { initialSteerState, reduceSteer, type QueuedMessage } from "../lib/steer";

interface ComposerProps {
  defaultSteerMode?: string;
  running: boolean;
  sendDisabled?: boolean;
  onSend: (text: string, attachments: Attachment[]) => void;
  onStop: () => void;
  onEnqueue: (text: string, attachments: Attachment[]) => void;
  onSteer: (text: string, attachments: Attachment[]) => void;
  onDequeue: (index: number) => void;
  onPickFiles: (query: string) => Promise<string[]>;
  onAttachFile: (path: string) => Promise<Attachment>;
  onContextChange?: (text: string, attachments: Attachment[]) => void;
}

const STEER_KEY = "rustyharness.steer-mode";

function filePickerMatch(text: string): { at: number; query: string } | null {
  const at = text.lastIndexOf("@");
  if (at < 0 || (at > 0 && !/\s/.test(text[at - 1]))) return null;
  const query = text.slice(at + 1);
  return /\s/.test(query) ? null : { at, query };
}

/** Message composer (PLAN §6, §3.22, §3.33). Enter sends,
 * Shift+Enter inserts a newline. While a run is active,
 * Queue mode shows cancellable chips; Steer mode injects. */
export default function Composer({
  defaultSteerMode,
  running,
  sendDisabled = false,
  onSend,
  onStop,
  onEnqueue,
  onSteer,
  onDequeue,
  onPickFiles,
  onAttachFile,
  onContextChange,
}: ComposerProps) {
  const [text, setText] = useState("");
  const [attachments, setAttachments] = useState<Attachment[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [steerState, setSteerState] = useState(() =>
    initialSteerState(
      defaultSteerMode === "steer" ||
        (defaultSteerMode === undefined &&
          typeof localStorage !== "undefined" &&
          localStorage.getItem(STEER_KEY) === "steer")
        ? "steer"
        : "queue",
    ),
  );
  const [pickerOpen, setPickerOpen] = useState(false);
  const [candidates, setCandidates] = useState<string[]>([]);
  const [pickerLoading, setPickerLoading] = useState(false);
  const [pickerError, setPickerError] = useState<string | null>(null);
  const pickerRequestRef = useRef(0);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const steerDefaultRef = useRef(defaultSteerMode);

  useEffect(() => {
    // The backend settings arrive asynchronously. Apply a newly loaded
    // default once, without overwriting a later manual toggle.
    if (defaultSteerMode === undefined || defaultSteerMode === steerDefaultRef.current) {
      return;
    }
    steerDefaultRef.current = defaultSteerMode;
    const mode = defaultSteerMode === "steer" ? "steer" : "queue";
    setSteerState((current) => reduceSteer(current, { type: "setMode", mode }).state);
  }, [defaultSteerMode]);

  useEffect(() => {
    onContextChange?.(text, attachments);
  }, [attachments, onContextChange, text]);

  useEffect(() => {
    const match = filePickerMatch(text);
    const request = ++pickerRequestRef.current;
    if (!match) {
      setPickerOpen(false);
      setPickerLoading(false);
      setPickerError(null);
      setCandidates([]);
      return;
    }
    setPickerOpen(true);
    setPickerLoading(true);
    setPickerError(null);
    setCandidates([]);
    const timeout = window.setTimeout(() => {
      void onPickFiles(match.query)
        .then((files) => {
          if (request === pickerRequestRef.current) setCandidates(files);
        })
        .catch((reason) => {
          if (request === pickerRequestRef.current) setPickerError(String(reason));
        })
        .finally(() => {
          if (request === pickerRequestRef.current) setPickerLoading(false);
        });
    }, 150);
    return () => {
      window.clearTimeout(timeout);
      if (pickerRequestRef.current === request) pickerRequestRef.current += 1;
    };
  }, [text, onPickFiles]);

  const submit = (): void => {
    const trimmed = text.trim();
    if (!trimmed) return;
    if (sendDisabled) {
      setError("Select a workspace, session, provider, and model first.");
      return;
    }
    const budgetError = overBudget(attachments);
    if (budgetError) {
      setError(budgetError);
      return;
    }
    const result = reduceSteer(steerState, { type: "submit", text: trimmed, running });
    setSteerState(result.state);
    if (result.sendNow) {
      if (steerState.mode === "steer" && running) {
        onSteer(trimmed, attachments);
      } else {
        onSend(trimmed, attachments);
      }
    } else if (result.queuedText) {
      onEnqueue(result.queuedText, attachments);
    }
    setText("");
    setAttachments([]);
    setError(null);
  };

  const addFiles = (files: FileList | null): void => {
    if (!files) return;
    for (const file of Array.from(files)) {
      if (file.size > 1_000_000) {
        setError(`${file.name}: file exceeds the 1 MB attachment limit`);
        continue;
      }
      void file.text()
        .then((content) => {
          const refusal = binaryRefusal(file.name, content);
          if (refusal) {
            setError(refusal);
            return;
          }
          setAttachments((current) => [...current, makeAttachment(file.name, content)]);
        })
        .catch((reason) => setError(String(reason)));
    }
  };

  const chooseFile = async (path: string): Promise<void> => {
    setPickerOpen(false);
    try {
      const attachment = await onAttachFile(path);
      const refusal = binaryRefusal(attachment.name, attachment.content);
      if (refusal) {
        setError(refusal);
        return;
      }
      setAttachments((current) => [...current, attachment]);
      setText((current) => {
        const match = filePickerMatch(current);
        if (!match) {
          const separator = current.length > 0 && !current.endsWith(" ") ? " " : "";
          return `${current}${separator}@${path} `;
        }
        return `${current.slice(0, match.at)}@${path} `;
      });
      setError(null);
    } catch (error) {
      setError(String(error));
    }
  };

  return (
    <form
      className="border-t border-line px-4 py-3"
      onSubmit={(e) => {
        e.preventDefault();
        submit();
      }}
      onDrop={(e) => {
        e.preventDefault();
        addFiles(e.dataTransfer.files);
      }}
      onDragOver={(e) => e.preventDefault()}
    >
      {attachments.length > 0 && (
        <div className="mb-2 flex flex-wrap gap-1" aria-label="Attachments">
          {attachments.map((attachment, index) => (
            <span
              key={`${attachment.name}-${index}`}
              className="flex items-center gap-1 rounded bg-surface-3 px-2 py-0.5 text-xs"
            >
              {attachment.name} · ~{attachment.tokenEstimate} tok
              <button
                type="button"
                aria-label={`Remove attachment ${attachment.name}`}
                onClick={() => setAttachments((current) => current.filter((_, itemIndex) => itemIndex !== index))}
              >
                ×
              </button>
            </span>
          ))}
        </div>
      )}
      {steerState.queued.length > 0 && (
        <div className="mb-2 flex flex-wrap gap-1" aria-label="Queued messages">
          {steerState.queued.map((queued: QueuedMessage) => (
            <span
              key={queued.id}
              className="flex items-center gap-1 rounded bg-warning-bg px-2 py-0.5 text-xs"
            >
              queued: {queued.text}
              <button
                type="button"
                aria-label={`Cancel queued message ${queued.text}`}
                onClick={() => {
                  const index = steerState.queued.findIndex((q) => q.id === queued.id);
                  setSteerState(reduceSteer(steerState, { type: "cancelQueued", id: queued.id }).state);
                  if (index >= 0) onDequeue(index);
                }}
              >
                ×
              </button>
            </span>
          ))}
        </div>
      )}
      {pickerOpen && (
        <div className="mb-2 max-h-40 overflow-auto rounded border border-line" aria-label="File picker">
          {pickerLoading && <p role="status" className="px-2 py-1 text-xs text-muted">Loading files…</p>}
          {pickerError && <p role="alert" className="px-2 py-1 text-xs text-danger">{pickerError}</p>}
          {!pickerLoading && !pickerError && candidates.length === 0 && (
            <p className="px-2 py-1 text-xs text-muted">No matching files.</p>
          )}
          {candidates.length > 0 && (
            <ul>
              {rankFiles(candidates, filePickerMatch(text)?.query ?? "").map((candidate) => (
                <li key={candidate}>
                  <button type="button" className="block w-full px-2 py-1 text-left text-sm hover:bg-surface-2" onClick={() => void chooseFile(candidate)}>
                    {candidate}
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
      <div className="flex items-end gap-2">
        <label className="sr-only" htmlFor="composer-text">Message</label>
        <textarea
          id="composer-text"
          ref={textareaRef}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              if (e.nativeEvent.isComposing || e.keyCode === 229) return;
              submit();
            }
          }}
          rows={2}
          className="flex-1 resize-y rounded border border-line px-3 py-2 bg-surface-1"
          placeholder="Message the agent… (@ to attach a file)"
        />
        <label className="cursor-pointer rounded border border-line px-3 py-2 text-sm">
          Attach
          <input type="file" multiple className="sr-only" onChange={(e) => addFiles(e.target.files)} />
        </label>
        <div className="flex flex-col gap-1" role="group" aria-label="Steer mode">
          <button
            type="button"
            aria-pressed={steerState.mode === "queue"}
            onClick={() => {
              if (typeof localStorage !== "undefined") localStorage.setItem(STEER_KEY, "queue");
              setSteerState(reduceSteer(steerState, { type: "setMode", mode: "queue" }).state);
            }}
            className="rounded border border-line px-2 py-0.5 text-xs border-line"
          >
            Queue
          </button>
          <button
            type="button"
            aria-pressed={steerState.mode === "steer"}
            onClick={() => {
              if (typeof localStorage !== "undefined") localStorage.setItem(STEER_KEY, "steer");
              setSteerState(reduceSteer(steerState, { type: "setMode", mode: "steer" }).state);
            }}
            className="rounded border border-line px-2 py-0.5 text-xs border-line"
          >
            Steer
          </button>
        </div>
        {running ? (
          <button
            type="button"
            onClick={onStop}
            className="rounded bg-danger px-4 py-2 text-sm font-semibold text-on-accent"
          >
            Stop
          </button>
        ) : (
          <button type="submit" disabled={sendDisabled} className="rounded bg-info px-4 py-2 text-sm font-semibold text-on-accent disabled:opacity-50">
            Send
          </button>
        )}
      </div>
      {error && (
        <p role="alert" className="mt-2 text-sm text-danger">
          {error}
        </p>
      )}
      <p className="mt-1 text-xs text-muted">
        Enter to send · Shift+Enter for newline · ~{estimateTokens(text)} tokens
      </p>
    </form>
  );
}
