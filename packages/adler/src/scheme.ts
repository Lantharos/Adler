import { createSignal } from "./signals.ts";
import type { Style, Surface } from "./style.ts";

export type Scheme = "light" | "dark";

export interface Toned {
  light: string;
  dark: string;
}

export type Color = string | Toned;

export const [scheme, setScheme] = createSignal<Scheme>("dark");

export function tone(color: Color): string {
  return typeof color === "string" ? color : color[scheme()];
}

const SURFACE_COLORS = ["background", "borderColor", "tint"] as const;
const VARIANTS = ["hover", "pressed", "groupHover", "groupPressed", "starting"] as const;

function surfaceToned(surface: Surface | undefined): boolean {
  return !!surface && SURFACE_COLORS.some((key) => typeof surface[key] === "object");
}

export function toned(style: Style): boolean {
  return typeof style.color === "object" || surfaceToned(style) || VARIANTS.some((variant) => surfaceToned(style[variant]));
}

function resolveSurface<T extends Surface>(surface: T): T {
  const resolved = { ...surface };
  for (const key of SURFACE_COLORS) if (surface[key] !== undefined) resolved[key] = tone(surface[key]);
  return resolved;
}

export function resolve(style: Style): Style {
  const resolved = resolveSurface(style);
  if (style.color !== undefined) resolved.color = tone(style.color);
  for (const variant of VARIANTS) {
    const surface = style[variant];
    if (surface) resolved[variant] = resolveSurface(surface);
  }
  return resolved;
}
