import { listen } from "@tauri-apps/api/event";

export type Snapshot<T> =
  | { status: "ok"; data: T }
  | { status: "unavailable"; message: string };

/**
 * Subscribes to `snapshot:<key>` and invokes `onUpdate` with each envelope.
 * Returns an unlisten function for cleanup.
 */
export function subscribeSnapshot<T>(
  key: string,
  onUpdate: (s: Snapshot<T>) => void,
): Promise<() => void> {
  return listen<Snapshot<T>>(`snapshot:${key}`, (event) => onUpdate(event.payload));
}
