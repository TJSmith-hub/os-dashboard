import type { Component } from "svelte";
import Clock from "./widgets/Clock.svelte";
import Gpu from "./widgets/Gpu.svelte";
import System from "./widgets/System.svelte";
import Unavailable from "./widgets/Unavailable.svelte";

/**
 * Widget key -> component. Adding a widget is one import and one entry here.
 * Later tasks append to this map; nothing else in the frontend needs to change.
 */
export const widgetRegistry: Record<string, Component<any>> = {
  clock: Clock,
  system: System,
  gpu: Gpu,
};

export function resolveWidget(key: string): Component<any> {
  return widgetRegistry[key] ?? Unavailable;
}
