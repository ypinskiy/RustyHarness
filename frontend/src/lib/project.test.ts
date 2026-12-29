import { describe, expect, it } from "vitest";
import { parseTodos } from "./project";

describe("parseTodos", () => {
  it("parses done and open checkboxes with line numbers", () => {
    const items = parseTodos("# TODO\n\n- [ ] first\n- [x] done\n- [X] also done\nplain\n");
    expect(items).toEqual([
      { text: "first", done: false, line: 3 },
      { text: "done", done: true, line: 4 },
      { text: "also done", done: true, line: 5 },
    ]);
  });
});
