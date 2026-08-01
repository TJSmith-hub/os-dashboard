import { describe, it, expect } from "vitest";
import { resolveWidget, widgetRegistry } from "./registry";
import Unavailable from "./widgets/Unavailable.svelte";

describe("resolveWidget", () => {
  it("returns the registered component for a known key", () => {
    expect(resolveWidget("clock")).toBe(widgetRegistry["clock"]);
  });

  it("falls back to Unavailable for an unknown key", () => {
    expect(resolveWidget("nonsense")).toBe(Unavailable);
  });
});
