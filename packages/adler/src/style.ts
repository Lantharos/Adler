import type { Color } from "./scheme.ts";

export type Length = number | `${number}%` | "auto";
export type Align = "start" | "center" | "end" | "stretch" | "between" | "around" | "evenly";

export interface Surface {
  background?: Color;
  borderColor?: Color;
}

export interface Style extends Surface {
  display?: "flex" | "grid" | "none";
  direction?: "row" | "column";
  wrap?: boolean;
  grow?: number;
  shrink?: number;
  gap?: number;
  padding?: [number, number, number, number];
  margin?: [number, number, number, number];
  width?: Length;
  height?: Length;
  minWidth?: Length;
  minHeight?: Length;
  maxWidth?: Length;
  maxHeight?: Length;
  align?: Align;
  justify?: Align;
  borderWidth?: number;
  radius?: number;
  glass?: boolean;
  color?: Color;
  fontSize?: number;
  fontWeight?: number;
  textAlign?: "start" | "center" | "end";
  hover?: Surface;
  pressed?: Surface;
}
