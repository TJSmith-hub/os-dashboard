import { describe, it, expect } from "vitest";
import { loadLayout } from "./layout-source";

describe("loadLayout", () => {
  it("returns the slots when the command resolves", async () => {
    const slots = [{ widget: "clock", x: 0, y: 0, w: 4, h: 2 }];
    const result = await loadLayout(async () => slots);
    expect(result).toEqual({ ok: true, slots });
  });

  it("reports a rejected command as an error instead of throwing", async () => {
    const result = await loadLayout(async () => {
      throw new Error("config.json is malformed: expected value at line 1");
    });
    expect(result.ok).toBe(false);
    if (!result.ok) expect(result.error).toContain("malformed");
  });

  it("handles a non-Error rejection value", async () => {
    const result = await loadLayout(async () => {
      throw "plain string failure";
    });
    expect(result).toEqual({ ok: false, error: "plain string failure" });
  });
});
