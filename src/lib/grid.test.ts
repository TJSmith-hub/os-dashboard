import { describe, it, expect } from "vitest";
import { slotStyle } from "./grid";

describe("slotStyle", () => {
  it("converts a slot to a 1-indexed CSS grid-area", () => {
    expect(slotStyle({ widget: "clock", x: 0, y: 0, w: 4, h: 2 })).toBe(
      "grid-area: 1 / 1 / span 2 / span 4;",
    );
  });

  it("offsets non-zero positions correctly", () => {
    expect(slotStyle({ widget: "gpu", x: 8, y: 2, w: 4, h: 2 })).toBe(
      "grid-area: 3 / 9 / span 2 / span 4;",
    );
  });

  it("clamps zero-sized slots to one cell so they stay visible", () => {
    expect(slotStyle({ widget: "x", x: 0, y: 0, w: 0, h: 0 })).toBe(
      "grid-area: 1 / 1 / span 1 / span 1;",
    );
  });
});
