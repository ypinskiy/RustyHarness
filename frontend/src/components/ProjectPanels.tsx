import { useState } from "react";
import { parseTodos } from "../lib/project";
import Markdown from "./Markdown";

/** Collapsed "Project Summary" panel from PROJECT.md (§3.17). */
export function ProjectSummary({ content }: { content: string | null }) {
  const [open, setOpen] = useState(false);
  if (!content) return null;
  return (
    <section className="border-b border-neutral-300 px-4 py-2 dark:border-neutral-700">
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="text-sm font-semibold"
      >
        Project Summary {open ? "▾" : "▸"}
      </button>
      {open && (
        <div className="mt-2 max-h-64 overflow-auto">
          <Markdown text={content} />
        </div>
      )}
    </section>
  );
}

/** Live TODO.md panel: completed steps struck through. */
export function TodoPanel({ content }: { content: string | null }) {
  const [open, setOpen] = useState(true);
  if (!content) return null;
  const items = parseTodos(content);
  if (items.length === 0) return null;
  const done = items.filter((item) => item.done).length;
  return (
    <section className="border-b border-neutral-300 px-4 py-2 dark:border-neutral-700">
      <button
        type="button"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="text-sm font-semibold"
      >
        TODO {open ? "▾" : "▸"}{" "}
        <span className="font-normal text-neutral-500">
          {done}/{items.length} done
        </span>
      </button>
      {open && (
        <ul className="mt-1 space-y-0.5 text-sm">
          {items.map((item) => (
            <li key={item.line} className={item.done ? "text-neutral-500 line-through" : ""}>
              <span aria-hidden>{item.done ? "☑" : "☐"}</span> {item.text}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
