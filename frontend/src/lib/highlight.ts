type Highlighter = typeof import("highlight.js/lib/core").default;

let highlighterPromise: Promise<Highlighter> | null = null;

/** Load the syntax highlighter and its small language set on demand. */
export function loadHighlighter(): Promise<Highlighter> {
  if (!highlighterPromise) {
    highlighterPromise = (async () => {
      const [
        { default: hljs },
        { default: bash },
        { default: css },
        { default: json },
        { default: markdown },
        { default: python },
        { default: rust },
        { default: typescript },
        { default: xml },
      ] = await Promise.all([
        import("highlight.js/lib/core"),
        import("highlight.js/lib/languages/bash"),
        import("highlight.js/lib/languages/css"),
        import("highlight.js/lib/languages/json"),
        import("highlight.js/lib/languages/markdown"),
        import("highlight.js/lib/languages/python"),
        import("highlight.js/lib/languages/rust"),
        import("highlight.js/lib/languages/typescript"),
        import("highlight.js/lib/languages/xml"),
      ]);
      hljs.registerLanguage("bash", bash);
      hljs.registerLanguage("css", css);
      hljs.registerLanguage("json", json);
      hljs.registerLanguage("markdown", markdown);
      hljs.registerLanguage("python", python);
      hljs.registerLanguage("rust", rust);
      hljs.registerLanguage("typescript", typescript);
      hljs.registerLanguage("xml", xml);
      hljs.registerLanguage("html", xml);
      return hljs;
    })().catch((error) => {
      highlighterPromise = null;
      throw error;
    });
  }
  return highlighterPromise;
}
