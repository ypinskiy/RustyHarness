import { describe, expect, it } from "vitest";
import { formatElapsed } from "./time";

describe("formatElapsed", () => {
  it("formats sub-second and seconds with one decimal", () => {
    expect(formatElapsed(800)).toBe("0.8s");
    expect(formatElapsed(12_400)).toBe("12.4s");
    expect(formatElapsed(59_900)).toBe("59.9s");
  });

  it("formats minutes without decimals", () => {
    expect(formatElapsed(60_000)).toBe("1m 0s");
    expect(formatElapsed(83_000)).toBe("1m 23s");
    expect(formatElapsed(2_400_000)).toBe("40m 0s");
  });
});
