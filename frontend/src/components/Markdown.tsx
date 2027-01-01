import DOMPurify from "dompurify";
import hljs from "highlight.js/lib/core";
import bash from "highlight.js/lib/languages/bash";
import css from "highlight.js/lib/languages/css";
import json from "highlight.js/lib/languages/json";
import markdown from "highlight.js/lib/languages/markdown";
import python from "highlight.js/lib/languages/python";
import rust from "highlight.js/lib/languages/rust";
import typescript from "highlight.js/lib/languages/typescript";
import xml from "highlight.js/lib/languages/xml";
import { marked } from "marked";
import { useEffect, useMemo, useRef } from "react";
import "highlight.js/styles/github.css";

hljs.registerLanguage("bash", bash);
hljs.registerLanguage("css", css);
hljs.registerLanguage("json", json);
hljs.registerLanguage("markdown", markdown);
hljs.registerLanguage("python", python);
hljs.registerLanguage("rust", rust);
hljs.registerLanguage("typescript", typescript);
hljs.registerLanguage("xml", xml);
hljs.registerLanguage("html", xml);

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
      hljs.highlightElement(node as HTMLElement);
      const pre = node.parentElement;
      if (pre && !pre.querySelector("button")) {
        const button = document.createElement("button");
        button.type = "button";
        button.textContent = "Copy";
        button.className =
          "absolute right-2 top-2 rounded border border-line bg-white px-2 py-0.5 text-xs border-line bg-surface-1";
        let timeout: number | undefined;
        const onClick = () => {
          void navigator.clipboard?.writeText(node.textContent ?? "");
          button.textContent = "Copied!";
          if (timeout !== undefined) window.clearTimeout(timeout);
          timeout = window.setTimeout(() => {
            button.textContent = "Copy";
          }, 1200);
        };
        button.addEventListener("click", onClick);
        pre.classList.add("relative");
        pre.appendChild(button);
        cleanups.push(() => {
          button.removeEventListener("click", onClick);
          if (timeout !== undefined) window.clearTimeout(timeout);
        });
      }
    });
    return () => cleanups.forEach((cleanup) => cleanup());
  }, [html]);
  return (
    <div
      ref={ref}
      className="markdown prose-sm max-w-none"
      dangerouslySetInnerHTML={{ __html: html }}
    />
  );
}
