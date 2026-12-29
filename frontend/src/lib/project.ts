/** Parse `- [ ]` / `- [x]` checkbox lines from TODO.md
 * (mirrors `skills::project::parse_todos`). */

export interface TodoItem {
  text: string;
  done: boolean;
  line: number;
}

export function parseTodos(text: string): TodoItem[] {
  const items: TodoItem[] = [];
  text.split("\n").forEach((line, index) => {
    const trimmed = line.trimStart();
    if (!trimmed.startsWith("- [") || trimmed.length < 5 || trimmed[4] !== "]") return;
    const mark = trimmed[3];
    if (mark !== " " && mark !== "x" && mark !== "X") return;
    items.push({ text: trimmed.slice(5).trim(), done: mark === "x" || mark === "X", line: index + 1 });
  });
  return items;
}
