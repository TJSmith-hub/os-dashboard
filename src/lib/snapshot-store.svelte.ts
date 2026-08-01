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
