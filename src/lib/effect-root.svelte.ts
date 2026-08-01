/**
 * Test-only helper: runs `fn` inside an effect root so code using `$effect`
 * (such as `snapshotStore`) can be exercised outside of a component.
 *
 * `$effect.root` is itself a rune, so it can only be called from a file the
 * Svelte compiler processes (`.svelte` or `.svelte.js/ts`). This wrapper lets
 * plain `.test.ts` files drive it without containing rune syntax themselves.
 *
 * It lives in its own module rather than beside the code it tests, so no
 * production module exports test scaffolding into the app bundle.
 */
export function runInEffectRoot<T>(fn: () => T): { result: T; cleanup: () => void } {
  let result!: T;
  const cleanup = $effect.root(() => {
    result = fn();
  });
  return { result, cleanup };
}
