import type { Color } from "./scheme.ts";

export type Length = number | `${number}%` | "auto";
export type Align = "start" | "center" | "end" | "stretch" | "between" | "around" | "evenly";

export interface Surface {
  background?: Color;
  borderColor?: Color;
  tint?: Color;
  x?: number;
  y?: number;
  scale?: number;
  rotate?: number;
  opacity?: number;
  squeeze?: boolean;
}

export type Inset = number | null;

export interface Shadow {
  x?: number;
  y?: number;
  blur?: number;
  spread?: number;
  color: Color;
}

export interface Style extends Surface {
  display?: "flex" | "grid" | "none";
  position?: "relative" | "absolute";
  inset?: [Inset, Inset, Inset, Inset];
  direction?: "row" | "column";
  wrap?: boolean;
  grow?: number;
  shrink?: number;
  /** How long it is before it grows or shrinks. */
  basis?: Length;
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
  /** Takes the place of the `align` of the view around it. */
  self?: "start" | "center" | "end" | "stretch";
  backgroundFade?: "top" | "right" | "bottom" | "left";
  borderWidth?: number;
  radius?: number;
  /** Keeps the radius when corners are square, for drawings of things that are round. */
  round?: boolean;
  /** Blurs what is behind the background. Where the desktop can't do that, the background is solid. */
  glass?: boolean;
  glassShade?: number;
  glassScheme?: "light" | "dark";
  lens?: boolean;
  color?: Color;
  fontFamily?: string;
  fontSize?: number;
  fontWeight?: number;
  textAlign?: "start" | "center" | "end";
  truncate?: boolean | "middle";
  tracking?: number;
  lineHeight?: number;
  tabular?: boolean;
  family?: "sans" | "mono" | "emoji";
  textShadow?: Shadow;
  boxShadow?: Shadow;
  iconShadow?: Shadow;
  clip?: boolean;
  scrollFade?: [number, number];
  origin?: [number, number];
  delay?: number;
  settle?: "snappy" | "release" | "thrown" | "arrive" | "follow" | "smooth";
  settleDuration?: number;
  transitionKey?: number;
  layoutId?: string;
  morph?: "top" | "bottom";
  jump?: { id: string; x?: number; y?: number; going: boolean };
  group?: boolean;
  hover?: Surface;
  pressed?: Surface;
  groupHover?: Surface;
  groupPressed?: Surface;
  starting?: Surface;
}
