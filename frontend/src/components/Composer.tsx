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
  running: boolean;
  onSend: (text: string, attachments: Attachment[]) => void;
  onStop: () => void;
  onEnqueue: (text: string) => void;
  onSteer: (text: string) => void;
  onDequeue: (index: number) => void;
  onPickFiles: (query: string) => Promise<string[]>;
}

const STEER_KEY = "rustyharness.steer-mode";

/** Message composer (PLAN §6, §3.22, §3.33). Enter sends,
 * Shift+Enter inserts a newline. While a run is active,
 * Queue mode shows cancellable chips; Steer mode injects. */
export default function Composer({
  running,
  onSend,
  onStop,
  onEnqueue,
  onSteer,
  onDequeue,
  onPickFiles,
}: ComposerProps) {
  const [text, setText] = useState("");
  const [attachments, setAttachments] = useState<Attachment[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [steerState, setSteerState] = useState(() =>
    initialSteerState(
      typeof localStorage !== "undefined" && localStorage.getItem(STEER_KEY) === "steer"
        ? "steer"
        : "queue",
    ),
  );
  const [pickerOpen, setPickerOpen] = useState(false);
  const [candidates, setCandidates] = useState<string[]>([]);
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    const at = text.lastIndexOf("@");
    if (at >= 0 && !text.slice(at).includes(" ")) {
      setPickerOpen(true);
      void onPickFiles(text.slice(at + 1)).then(setCandidates);
    } else {
      setPickerOpen(false);
    }
  }, [text, onPickFiles]);

  const submit = (): void => {
    const trimmed = text.trim();
    if (!trimmed) return;
    const budgetError = overBudget(attachments);
    if (budgetError) {
      setError(budgetError);
      return;
    }
    const result = reduceSteer(steerState, { type: "submit", text: trimmed, running });
    setSteerState(result.state);
    if (result.sendNow) {
      if (steerState.mode === "steer" && running) {
        onSteer(trimmed);
      } else {
        onSend(trimmed, attachments);
      }
    } else if (result.queuedText) {
      onEnqueue(result.queuedText);
    }
    setText("");
    setAttachments([]);
    setError(null);
  };

  const addFiles = (files: FileList | null): void => {
    if (!files) return;
    for (const file of Array.from(files)) {
      void file.text().then((content) => {
        const refusal = binaryRefusal(file.name, content);
        if (refusal) {
          setError(refusal);
          return;
        }
        setAttachments((current) => [...current, makeAttachment(file.name, content)]);
      });
    }
  };

  const chooseFile = (path: string): void => {
    void fetch(`file://${path}`).catch(() => undefined);
    setText((current) => {
      const at = current.lastIndexOf("@");
      return `${current.slice(0, at)}@${path} `;
    });
    setPickerOpen(false);
  };

  return (
    <form
      className="border-t border-neutral-300 px-4 py-3 dark:border-neutral-700"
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
          {attachments.map((attachment) => (
            <span
              key={attachment.name}
              className="flex items-center gap-1 rounded bg-neutral-200 px-2 py-0.5 text-xs dark:bg-neutral-800"
            >
              {attachment.name} · ~{attachment.tokenEstimate} tok
              <button
                type="button"
                aria-label={`Remove attachment ${attachment.name}`}
                onClick={() => setAttachments((current) => current.filter((a) => a !== attachment))}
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
              className="flex items-center gap-1 rounded bg-amber-100 px-2 py-0.5 text-xs dark:bg-amber-900"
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
      {pickerOpen && candidates.length > 0 && (
        <ul aria-label="File picker" className="mb-2 max-h-40 overflow-auto rounded border border-neutral-300 dark:border-neutral-700">
          {rankFiles(candidates, text.slice(text.lastIndexOf("@") + 1)).map((candidate) => (
            <li key={candidate}>
              <button type="button" className="block w-full px-2 py-1 text-left text-sm hover:bg-neutral-100 dark:hover:bg-neutral-800" onClick={() => chooseFile(candidate)}>
                {candidate}
              </button>
            </li>
          ))}
        </ul>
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
              submit();
            }
          }}
          rows={2}
          className="flex-1 resize-y rounded border border-neutral-300 px-3 py-2 dark:border-neutral-700 dark:bg-neutral-900"
          placeholder="Message the agent… (@ to attach a file)"
        />
        <label className="cursor-pointer rounded border border-neutral-300 px-3 py-2 text-sm dark:border-neutral-700">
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
            className="rounded border border-neutral-300 px-2 py-0.5 text-xs dark:border-neutral-700"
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
            className="rounded border border-neutral-300 px-2 py-0.5 text-xs dark:border-neutral-700"
          >
            Steer
          </button>
        </div>
        {running ? (
          <button
            type="button"
            onClick={onStop}
            className="rounded bg-red-600 px-4 py-2 text-sm font-semibold text-white"
          >
            Stop
          </button>
        ) : (
          <button type="submit" className="rounded bg-blue-600 px-4 py-2 text-sm font-semibold text-white">
            Send
          </button>
        )}
      </div>
      {error && (
        <p role="alert" className="mt-2 text-sm text-red-600 dark:text-red-400">
          {error}
        </p>
      )}
      <p className="mt-1 text-xs text-neutral-500">
        Enter to send · Shift+Enter for newline · ~{estimateTokens(text)} tokens
      </p>
    </form>
  );
}
