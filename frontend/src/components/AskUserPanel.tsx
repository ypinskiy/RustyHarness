export interface AskUserPrompt {
  id: string;
  question: string;
  kind: string;
  options: string[];
}

/** Pinned ask_user panel above the composer (PLAN §3.18).
 * Answering resumes the paused run; cancel discards it. */
export default function AskUserPanel({
  prompt,
  onAnswer,
  pending = false,
}: {
  prompt: AskUserPrompt | null;
  onAnswer: (id: string, answer: string | null) => void;
  pending?: boolean;
}) {
  if (!prompt) return null;
  return (
    <section
      aria-label="Agent question"
      aria-busy={pending}
      className="border-t border-warning bg-warning-bg px-4 py-3"
    >
      <p className="font-semibold">{prompt.question}</p>
      {prompt.kind === "multiple_choice" && prompt.options.length > 0 ? (
        <div className="mt-2 flex flex-wrap gap-2">
          {prompt.options.map((option, index) => (
            <button
              key={`${option}-${index}`}
              type="button"
              disabled={pending}
              onClick={() => onAnswer(prompt.id, option)}
              className="rounded border border-warning px-3 py-1 text-sm"
            >
              {option}
            </button>
          ))}
        </div>
      ) : (
        <form
          className="mt-2 flex gap-2"
          onSubmit={(e) => {
            e.preventDefault();
            const input = e.currentTarget.elements.namedItem("answer") as HTMLInputElement;
            onAnswer(prompt.id, input.value);
          }}
        >
          <label className="sr-only" htmlFor={`ask-user-answer-${prompt.id}`}>Your answer</label>
          <input
            id={`ask-user-answer-${prompt.id}`}
            name="answer"
            autoFocus
            disabled={pending}
            className="flex-1 rounded border border-line px-3 py-1 bg-surface-1"
            placeholder="Your answer…"
          />
          <button type="submit" disabled={pending} className="rounded bg-info px-3 py-1 text-sm font-semibold text-on-accent">
            Answer
          </button>
        </form>
      )}
      <button
        type="button"
        disabled={pending}
        onClick={() => onAnswer(prompt.id, null)}
        className="mt-2 text-sm text-muted underline disabled:opacity-50"
      >
        Cancel question
      </button>
    </section>
  );
}
