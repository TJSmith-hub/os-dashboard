export type WidgetSlot = {
  widget: string;
  x: number;
  y: number;
  w: number;
  h: number;
};

/**
 * CSS grid is 1-indexed; layout.json is 0-indexed. A zero span would make the
 * widget invisible, so spans are clamped to at least one cell.
 */
export function slotStyle(slot: WidgetSlot): string {
  const row = slot.y + 1;
  const col = slot.x + 1;
  const h = Math.max(1, slot.h);
  const w = Math.max(1, slot.w);
  return `grid-area: ${row} / ${col} / span ${h} / span ${w};`;
}
