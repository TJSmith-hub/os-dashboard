import { describe, it, expect, vi, beforeEach } from "vitest";
import { tick } from "svelte";

// `$effect` (used inside `snapshotStore`) only runs once its surrounding
// effect root's batch has been flushed, and that flush happens on a
// microtask — so these tests `await tick()` rather than using `flushSync`,
// which does not flush a brand-new, never-yet-traversed root synchronously.
// `$effect.root` itself is a rune and only works from a file the Svelte
// compiler processes, so the root is created via `runInEffectRoot`, a helper
// exported from `effect-root.svelte.ts` — this plain `.test.ts` file
// never needs to contain rune syntax itself.

const subscribeSnapshot = vi.fn();

vi.mock("./snapshots", () => ({
  subscribeSnapshot: (...args: unknown[]) => subscribeSnapshot(...args),
}));

const { snapshotStore } = await import("./snapshot-store.svelte");
const { runInEffectRoot } = await import("./effect-root.svelte");

describe("snapshotStore", () => {
  beforeEach(() => {
    subscribeSnapshot.mockReset();
  });

  it("exposes null before the first envelope arrives", async () => {
    subscribeSnapshot.mockReturnValue(Promise.resolve(() => {}));

    const { result: store, cleanup } = runInEffectRoot(() => snapshotStore<unknown>("system"));
    await tick();

    expect(store.current).toBeNull();
    cleanup();
  });

  it("surfaces the envelope passed to the subscription callback", async () => {
    type Payload = { value: number };
    let deliver: ((s: { status: "ok"; data: Payload }) => void) | undefined;
    subscribeSnapshot.mockImplementation((_key: string, onUpdate: typeof deliver) => {
      deliver = onUpdate;
      return Promise.resolve(() => {});
    });

    const { result: store, cleanup } = runInEffectRoot(() => snapshotStore<Payload>("system"));
    await tick();

    expect(deliver).toBeDefined();
    deliver!({ status: "ok", data: { value: 42 } });

    expect(store.current).toEqual({ status: "ok", data: { value: 42 } });
    cleanup();
  });

  it("unsubscribes when the effect root is cleaned up", async () => {
    const unsub = vi.fn();
    subscribeSnapshot.mockReturnValue(Promise.resolve(unsub));

    const { cleanup } = runInEffectRoot(() => snapshotStore<unknown>("system"));
    await tick();
    cleanup();

    // The unlisten promise resolves asynchronously; give it a tick.
    await Promise.resolve();
    await Promise.resolve();

    expect(unsub).toHaveBeenCalled();
  });
});
