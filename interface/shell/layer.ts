import type { AdlerNode } from "../nodes/props.ts";

export interface Margin {
  top?: number;
  right?: number;
  bottom?: number;
  left?: number;
}

export function showLayer(width: number, height: number, exclusiveZone = 0, margin: Margin = {}): void {
  adler.layer(width, height, exclusiveZone, margin.top ?? 0, margin.right ?? 0, margin.bottom ?? 0, margin.left ?? 0);
}

export function hideLayer(): void {
  adler.layer(null);
}

export function focusLayer(layer: AdlerNode): void {
  adler.focusLayer(layer.id);
}

export function revealSession(): void {
  adler.revealSession();
}
