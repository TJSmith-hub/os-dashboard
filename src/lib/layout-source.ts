import { invoke } from "@tauri-apps/api/core";
import type { WidgetSlot } from "./grid";

export type LayoutResult =
  | { ok: true; slots: WidgetSlot[] }
  | { ok: false; error: string };

/**
 * Loads the grid layout from the Rust side, turning a rejected command into a
 * value rather than an exception. `invokeFn` is injected so tests can exercise
 * both outcomes without a Tauri host.
 */
export async function loadLayout(
  invokeFn: (cmd: string) => Promise<unknown> = (cmd) => invoke(cmd),
): Promise<LayoutResult> {
  try {
    return { ok: true, slots: (await invokeFn("get_layout")) as WidgetSlot[] };
  } catch (e) {
    return { ok: false, error: String(e) };
  }
}
