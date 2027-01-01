import DOMPurify from "dompurify";
import { marked } from "marked";
import { useEffect, useMemo, useRef } from "react";
import { loadHighlighter } from "../lib/highlight";

/** Render untrusted model output as sanitized Markdown. Parsing is
 * memoized so unrelated React renders do not repeatedly process the same
 * transcript, while streaming text still updates incrementally. */
export default function Markdown({ text }: { text: string }) {
  const ref = useRef<HTMLDivElement>(null);
  const html = useMemo(
    () => DOMPurify.sanitize(marked.parse(text, { breaks: true }) as string),
    [text],
  );

  useEffect(() => {
    const root = ref.current;
    if (!root) return;
    const cleanups: Array<() => void> = [];
    root.querySelectorAll("pre code").forEach((node) => {
      const pre = node.parentElement;
      if (!pre || pre.querySelector("button[data-markdown-copy]")) return;
      const button = document.createElement("button");
      button.type = "button";
      button.dataset.markdownCopy = "true";
      button.textContent = "Copy";
      button.className =
        "absolute right-2 top-2 rounded border border-line bg-surface-1 px-2 py-0.5 text-xs text-ink";
      let timeout: number | undefined;
      const onClick = () => {
        void (async () => {
          try {
            if (!navigator.clipboard?.writeText) throw new Error("Clipboard unavailable");
            await navigator.clipboard.writeText(node.textContent ?? "");
            button.textContent = "Copied!";
          } catch {
            button.textContent = "Copy failed";
          }
          if (timeout !== undefined) window.clearTimeout(timeout);
          timeout = window.setTimeout(() => {
            button.textContent = "Copy";
          }, 1200);
        })();
      };
      button.addEventListener("click", onClick);
      pre.classList.add("relative");
      pre.appendChild(button);
      cleanups.push(() => {
        button.removeEventListener("click", onClick);
        if (timeout !== undefined) window.clearTimeout(timeout);
        button.remove();
      });
    });
    return () => cleanups.forEach((cleanup) => cleanup());
  }, [html]);

  useEffect(() => {
    const root = ref.current;
    if (!root) return;
    let cancelled = false;
    void loadHighlighter()
      .then((hljs) => {
        if (cancelled || !ref.current) return;
        ref.current.querySelectorAll("pre code").forEach((node) => {
          hljs.highlightElement(node as HTMLElement);
        });
      })
      .catch(() => {
        // Plain, sanitized code remains readable if a language chunk fails.
      });
    return () => {
      cancelled = true;
    };
  }, [html]);

  return (
    <div
      ref={ref}
      className="markdown max-w-none"
      dangerouslySetInnerHTML={{ __html: html }}
    />
  );
}
