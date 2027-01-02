import { createContext, createSignal, type Accessor } from "../core/signals.ts";
import type { Style, Surface } from "./style.ts";

export type Scheme = "light" | "dark";

export interface Toned {
  role?: string;
  light: string;
  dark: string;
  lightContrast?: string;
  darkContrast?: string;
}

export type Color = string | Toned;

export const [scheme, setScheme] = createSignal<Scheme>("dark");
export const [highContrast, setHighContrast] = createSignal(false);

type Palette = Record<Scheme, Record<string, string>>;
const [palette, setPalette] = createSignal<Palette | undefined>(undefined);
export { setPalette };

const scoped = createContext<Accessor<Scheme>>(scheme);

export function withScheme<T>(chosen: Accessor<Scheme> | null, render: () => T): T {
  const scope = chosen ?? scheme;
  const within = (made: unknown): unknown => {
    if (typeof made === "function") return () => scoped.provide(scope, () => within(made()));
    if (Array.isArray(made)) return made.map(within);
    return made;
  };
  return scoped.provide(scope, () => within(render())) as T;
}

export function tone(color: Color): string {
  if (typeof color === "string") return color;
  const shown = scoped.use()();
  return (highContrast() ? color[`${shown}Contrast`] : undefined) ?? (color.role && palette()?.[shown][color.role]) ?? color[shown];
}

const SURFACE_COLORS = ["background", "borderColor", "tint"] as const;
const VARIANTS = ["hover", "pressed", "groupHover", "groupPressed", "starting"] as const;

function surfaceToned(surface: Surface | undefined): boolean {
  return !!surface && SURFACE_COLORS.some((key) => typeof surface[key] === "object");
}

const SHADOWS = ["textShadow", "iconShadow", "boxShadow"] as const;

export function toned(style: Style): boolean {
  return typeof style.color === "object" || SHADOWS.some((key) => typeof style[key]?.color === "object") || surfaceToned(style) || VARIANTS.some((variant) => surfaceToned(style[variant]));
}

function resolveSurface<T extends Surface>(surface: T): T {
  const resolved = { ...surface };
  for (const key of SURFACE_COLORS) if (surface[key] !== undefined) resolved[key] = tone(surface[key]);
  return resolved;
}

export function resolve(style: Style): Style {
  if (!toned(style)) return style;
  const resolved = resolveSurface(style);
  if (style.color !== undefined) resolved.color = tone(style.color);
  for (const key of SHADOWS) {
    const shadow = style[key];
    if (shadow) resolved[key] = { ...shadow, color: tone(shadow.color) };
  }
  for (const variant of VARIANTS) {
    const surface = style[variant];
    if (surface) resolved[variant] = resolveSurface(surface);
  }
  return resolved;
}
