import { host } from "../core/host.ts";
import type { AdlerNode } from "../nodes/props.ts";

export interface PlacedView {
  node: number;
  x: number;
  y: number;
  width: number;
  height: number;
}

export function places(): PlacedView[] {
  const values = adler.places();
  return Array.from({ length: values.length / 5 }, (_, index) => {
    const [node, x, y, width, height] = values.slice(index * 5, index * 5 + 5) as [number, number, number, number, number];
    return { node, x, y, width, height };
  });
}

export function holds(ancestor: AdlerNode, node: number): boolean {
  return host.holds(ancestor.id, node);
}
