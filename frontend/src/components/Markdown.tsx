import DOMPurify from "dompurify";
import hljs from "highlight.js";
import { marked } from "marked";
import { useEffect, useRef } from "react";
import "highlight.js/styles/github.css";

/** Render untrusted model output as Markdown (PLAN §3.6):
 * parsed by `marked`, sanitized by DOMPurify before it ever
 * touches the DOM, syntax-highlighted with highlight.js, and
 * code blocks get a copy button. Re-renders incrementally as
 * streaming deltas arrive (each render is a fresh parse of
 * the accumulated text). */
export default function Markdown({ text }: { text: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const html = DOMPurify.sanitize(marked.parse(text, { breaks: true }) as string);
  useEffect(() => {
    const root = ref.current;
    if (!root) return;
    root.querySelectorAll("pre code").forEach((node) => {
      hljs.highlightElement(node as HTMLElement);
      const pre = node.parentElement;
      if (pre && !pre.querySelector("button")) {
        const button = document.createElement("button");
        button.type = "button";
        button.textContent = "Copy";
        button.className =
          "absolute right-2 top-2 rounded border border-neutral-300 bg-white px-2 py-0.5 text-xs dark:border-neutral-700 dark:bg-neutral-900";
        button.addEventListener("click", () => {
          void navigator.clipboard?.writeText(node.textContent ?? "");
          button.textContent = "Copied!";
          setTimeout(() => {
            button.textContent = "Copy";
          }, 1200);
        });
        pre.classList.add("relative");
        pre.appendChild(button);
      }
    });
  }, [html]);
  return (
    <div
      ref={ref}
      className="markdown prose-sm max-w-none"
      dangerouslySetInnerHTML={{ __html: html }}
    />
  );
}
