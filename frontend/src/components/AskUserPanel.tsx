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
}: {
  prompt: AskUserPrompt | null;
  onAnswer: (id: string, answer: string | null) => void;
}) {
  if (!prompt) return null;
  return (
    <section
      aria-label="Agent question"
      className="border-t border-warning bg-warning-bg px-4 py-3 bg-warning-bg"
    >
      <p className="font-semibold">{prompt.question}</p>
      {prompt.kind === "multiple_choice" && prompt.options.length > 0 ? (
        <div className="mt-2 flex flex-wrap gap-2">
          {prompt.options.map((option) => (
            <button
              key={option}
              type="button"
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
          <input
            name="answer"
            autoFocus
            className="flex-1 rounded border border-line px-3 py-1 border-line bg-surface-1"
            placeholder="Your answer…"
          />
          <button type="submit" className="rounded bg-info px-3 py-1 text-sm font-semibold text-on-accent">
            Answer
          </button>
        </form>
      )}
      <button
        type="button"
        onClick={() => onAnswer(prompt.id, null)}
        className="mt-2 text-sm text-muted underline"
      >
        Cancel question
      </button>
    </section>
  );
}
