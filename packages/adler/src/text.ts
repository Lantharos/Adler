import type { Measured } from "./host.ts";
import { createSignal } from "./signals.ts";
import type { Style } from "./style.ts";

export type { Measured };

const [scale, setScale] = createSignal(1);
export const textScale = scale;

export function setTextScale(next: number): void {
  if (next === scale()) return;
  adler.textScale(next);
  setScale(next);
}

export function measureText(text: string, style: Style): Measured {
  scale();
  return adler.measureText(text, style, typeof style.maxWidth === "number" ? style.maxWidth : undefined);
}
