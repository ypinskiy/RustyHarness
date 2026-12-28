import { describe, expect, it } from "vitest";
import { describeHealth } from "./health";

describe("describeHealth", () => {
  it("formats an ok result with a data directory", () => {
    expect(
      describeHealth({ ok: true, version: "0.1.0", global_dir: "C:/data" }),
    ).toBe("Backend ok · v0.1.0 · data: C:/data");
  });

  it("omits the data directory when unresolved", () => {
    expect(describeHealth({ ok: false, version: "0.1.0", global_dir: null })).toBe(
      "Backend unhealthy · v0.1.0",
    );
  });
});
