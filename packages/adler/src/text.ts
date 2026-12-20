import type { Measured } from "./host.ts";
import type { Style } from "./style.ts";

export type { Measured };

export function measureText(text: string, style: Style): Measured {
  return adler.measureText(text, style, typeof style.maxWidth === "number" ? style.maxWidth : undefined);
}
