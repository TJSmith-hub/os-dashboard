import { subscribeSnapshot, type Snapshot } from "./snapshots";

/**
 * Subscribes to one provider's snapshot stream for the lifetime of the calling
 * component. Returns an object whose `current` is the latest envelope, or null
 * before the first one arrives. Call this during component initialisation.
 */
export function snapshotStore<T>(key: string) {
  let snap = $state<Snapshot<T> | null>(null);

  $effect(() => {
    const unlisten = subscribeSnapshot<T>(key, (s) => (snap = s));
    return () => {
      unlisten.then((f) => f());
    };
  });

  return {
    get current() {
      return snap;
    },
  };
}

/**
 * Test-only helper: runs `fn` inside an effect root so that code using
 * `$effect` (such as `snapshotStore`) can be exercised outside of a component.
 * `$effect.root` is itself a rune, so it can only be called from a file the
 * Svelte compiler processes (`.svelte` or `.svelte.js/ts`) — this wrapper
 * exists so plain `.test.ts` files can drive it without containing rune
 * syntax themselves.
 */
export function runInEffectRoot<T>(fn: () => T): { result: T; cleanup: () => void } {
  let result!: T;
  const cleanup = $effect.root(() => {
    result = fn();
  });
  return { result, cleanup };
}
