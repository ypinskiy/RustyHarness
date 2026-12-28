/** Attachment rules (PLAN §3.22): text files only, token
 * estimates by chars/4, a shared budget, binary refusal. */

export const ATTACHMENT_BUDGET_TOKENS = 16_000;

const TEXT_EXTENSIONS = new Set([
  "txt",
  "md",
  "markdown",
  "rs",
  "ts",
  "tsx",
  "js",
  "jsx",
  "py",
  "json",
  "toml",
  "yaml",
  "yml",
  "html",
  "css",
  "sh",
  "bash",
  "zsh",
  "c",
  "h",
  "cpp",
  "hpp",
  "go",
  "java",
  "kt",
  "swift",
  "rb",
  "php",
  "sql",
  "xml",
  "csv",
  "lock",
  "ini",
  "cfg",
  "env",
]);

export interface Attachment {
  name: string;
  content: string;
  tokenEstimate: number;
}

export function estimateTokens(text: string): number {
  return Math.ceil(text.length / 4);
}

export function extensionOf(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot < 0 ? "" : name.slice(dot + 1).toLowerCase();
}

/** Refuse binary files: unknown extension, or NUL byte in the
 * first chunk. Returns a human-readable reason, or null. */
export function binaryRefusal(name: string, content: string): string | null {
  if (!TEXT_EXTENSIONS.has(extensionOf(name))) {
    return `${name}: binary or unsupported file type (text files only in v1)`;
  }
  if (content.includes("\0")) {
    return `${name}: contains binary data`;
  }
  return null;
}

export function makeAttachment(name: string, content: string): Attachment {
  return { name, content, tokenEstimate: estimateTokens(content) };
}

/** Budget check for the whole set; returns a refusal message
 * when over budget, else null. */
export function overBudget(attachments: Attachment[]): string | null {
  const total = attachments.reduce((sum, a) => sum + a.tokenEstimate, 0);
  if (total > ATTACHMENT_BUDGET_TOKENS) {
    return `Attachments use ~${total.toLocaleString()} tokens, over the ${ATTACHMENT_BUDGET_TOKENS.toLocaleString()}-token budget. Remove some files.`;
  }
  return null;
}

/** Subsequence fuzzy match: every character of `query` appears
 * in `candidate` in order (case-insensitive). */
export function fuzzyMatch(query: string, candidate: string): boolean {
  const q = query.toLowerCase();
  const c = candidate.toLowerCase();
  let qi = 0;
  for (const ch of c) {
    if (ch === q[qi]) qi += 1;
    if (qi >= q.length) return true;
  }
  return q.length === 0;
}

export function rankFiles(files: string[], query: string): string[] {
  return files
    .filter((f) => fuzzyMatch(query, f))
    .sort((a, b) => {
      const aStarts = a.toLowerCase().startsWith(query.toLowerCase());
      const bStarts = b.toLowerCase().startsWith(query.toLowerCase());
      return Number(bStarts) - Number(aStarts) || a.localeCompare(b);
    });
}
