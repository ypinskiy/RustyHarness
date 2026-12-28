import { describe, expect, it } from "vitest";
import {
  binaryRefusal,
  estimateTokens,
  makeAttachment,
  overBudget,
  rankFiles,
} from "./attachments";

describe("attachments", () => {
  it("estimates tokens by chars/4", () => {
    expect(estimateTokens("abcd")).toBe(1);
    expect(estimateTokens("abcde")).toBe(2);
  });

  it("refuses binary extensions and NUL bytes", () => {
    expect(binaryRefusal("photo.png", "data")).toContain("binary");
    expect(binaryRefusal("code.rs", "a\0b")).toContain("binary");
    expect(binaryRefusal("code.rs", "fn main()")).toBeNull();
  });

  it("flags over-budget sets", () => {
    const big = makeAttachment("big.txt", "x".repeat(70_000));
    expect(overBudget([big])).toContain("budget");
    expect(overBudget([makeAttachment("small.txt", "hi")])).toBeNull();
  });

  it("fuzzy-ranks files, prefix matches first", () => {
    const ranked = rankFiles(["src/main.rs", "src/lib.rs", "docs/readme.md"], "main");
    expect(ranked[0]).toBe("src/main.rs");
    expect(rankFiles(["a.rs", "b.rs"], "zzz")).toHaveLength(0);
  });
});
