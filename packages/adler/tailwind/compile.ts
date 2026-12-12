import type { Color } from "../src/scheme.ts";
import type { Align, Length, Style, Surface } from "../src/style.ts";

export interface Theme {
  colors?: Record<string, Color>;
}

const radii: Record<string, number> = { none: 0, sm: 2, "": 4, md: 6, lg: 8, xl: 12, "2xl": 16, "3xl": 24, full: 9999 };
const fontSizes: Record<string, number> = { xs: 12, sm: 14, base: 16, lg: 18, xl: 20, "2xl": 24, "3xl": 30, "4xl": 36 };
const fontWeights: Record<string, number> = { thin: 100, light: 300, normal: 400, medium: 500, semibold: 600, bold: 700 };
const aligns: Record<string, Align> = {
  start: "start",
  center: "center",
  end: "end",
  stretch: "stretch",
  between: "between",
  around: "around",
  evenly: "evenly",
};
const sides = { t: [0], r: [1], b: [2], l: [3], x: [1, 3], y: [0, 2], "": [0, 1, 2, 3] } as const;

const textAligns: Record<string, "start" | "center" | "end"> = { left: "start", start: "start", center: "center", right: "end", end: "end" };

export function compileClasses(classes: string, theme: Theme): Style {
  const style: Style = {};
  for (const name of classes.split(/\s+/).filter(Boolean)) {
    const [variant, utility] = name.includes(":") ? name.split(":", 2) as [string, string] : ["", name];
    if (variant === "hover" || variant === "active") {
      const surface = variant === "hover" ? (style.hover ??= {}) : (style.pressed ??= {});
      applySurface(surface, utility, theme, name);
    } else if (variant === "") {
      apply(style, utility, theme, name);
    } else {
      throw new Error(`Adler doesn't know the variant in "${name}"`);
    }
  }
  return style;
}

function applySurface(surface: Surface, utility: string, theme: Theme, name: string) {
  const [prefix, value] = split(utility);
  if (prefix === "bg") surface.background = color(value, theme, name);
  else if (prefix === "border") surface.borderColor = color(value, theme, name);
  else throw new Error(`"${name}" can only change background or border colors`);
}

function apply(style: Style, utility: string, theme: Theme, name: string) {
  const fixed: Record<string, Style> = {
    flex: { display: "flex" },
    grid: { display: "grid" },
    hidden: { display: "none" },
    "flex-row": { direction: "row" },
    "flex-col": { direction: "column" },
    "flex-wrap": { wrap: true },
    grow: { grow: 1 },
    "grow-0": { grow: 0 },
    "shrink-0": { shrink: 0 },
    border: { borderWidth: 1 },
    glass: { glass: true },
  };
  if (utility in fixed) {
    Object.assign(style, fixed[utility]);
    return;
  }
  const [prefix, value] = split(utility);
  const spacing = /^([pm])([trblxy]?)$/.exec(prefix);
  if (spacing) {
    const key = spacing[1] === "p" ? "padding" : "margin";
    const box = (style[key] ??= [0, 0, 0, 0]);
    for (const side of sides[spacing[2] as keyof typeof sides]) box[side] = length(value, name) as number;
    return;
  }
  switch (prefix) {
    case "gap":
      style.gap = length(value, name) as number;
      return;
    case "w":
    case "h":
    case "min-w":
    case "min-h":
    case "max-w":
    case "max-h":
      style[dimension(prefix)] = size(value, name);
      return;
    case "size":
      style.width = style.height = size(value, name);
      return;
    case "items":
      style.align = lookup(aligns, value, name);
      return;
    case "justify":
      style.justify = lookup(aligns, value, name);
      return;
    case "rounded":
      style.radius = value.startsWith("[") ? arbitrary(value, name) : lookup(radii, value, name);
      return;
    case "bg":
      style.background = color(value, theme, name);
      return;
    case "font":
      style.fontWeight = lookup(fontWeights, value, name);
      return;
    case "text":
      if (value in textAligns) style.textAlign = textAligns[value];
      else if (value in fontSizes) style.fontSize = fontSizes[value];
      else if (/^\[\d+(\.\d+)?px\]$/.test(value)) style.fontSize = arbitrary(value, name);
      else style.color = color(value, theme, name);
      return;
    case "border":
      if (/^\d+$/.test(value) || value.startsWith("[") && value.endsWith("px]")) style.borderWidth = length(value, name) as number;
      else style.borderColor = color(value, theme, name);
      return;
  }
  throw new Error(`Adler doesn't know the class "${name}"`);
}

function split(utility: string): [string, string] {
  const bracket = utility.indexOf("-[");
  if (bracket >= 0) return [utility.slice(0, bracket), utility.slice(bracket + 1)];
  const known = /^(min-w|min-h|max-w|max-h|[a-z]+)(?:-(.+))?$/.exec(utility);
  return known ? [known[1]!, known[2] ?? ""] : [utility, ""];
}

function dimension(prefix: string): "width" | "height" | "minWidth" | "minHeight" | "maxWidth" | "maxHeight" {
  const names = { w: "width", h: "height", "min-w": "minWidth", "min-h": "minHeight", "max-w": "maxWidth", "max-h": "maxHeight" } as const;
  return names[prefix as keyof typeof names];
}

function size(value: string, name: string): Length {
  if (value === "full") return "100%";
  if (value === "auto") return "auto";
  const fraction = /^(\d+)\/(\d+)$/.exec(value);
  if (fraction) return `${(Number(fraction[1]) / Number(fraction[2])) * 100}%`;
  return length(value, name);
}

function length(value: string, name: string): number {
  if (value.startsWith("[")) return arbitrary(value, name);
  const steps = Number(value);
  if (value === "" || Number.isNaN(steps)) throw new Error(`"${name}" needs a size`);
  return steps * 4;
}

function arbitrary(value: string, name: string): number {
  const pixels = /^\[(\d+(?:\.\d+)?)(?:px)?\]$/.exec(value);
  if (!pixels) throw new Error(`"${name}" takes a size in pixels`);
  return Number(pixels[1]);
}

function color(value: string, theme: Theme, name: string): Color {
  const [base, opacity] = value.split("/") as [string, string | undefined];
  const named: Record<string, Color> = { transparent: "#00000000", white: "#ffffff", black: "#000000", ...theme.colors };
  const found = base.startsWith("[#") ? base.slice(1, -1) : named[base];
  if (found === undefined) throw new Error(`"${name}" names no color`);
  if (typeof found === "string") return withOpacity(found, opacity, name);
  return { light: withOpacity(found.light, opacity, name), dark: withOpacity(found.dark, opacity, name) };
}

function withOpacity(hex: string, opacity: string | undefined, name: string): string {
  if (!/^#([0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(hex)) throw new Error(`"${name}" names no color`);
  if (opacity === undefined) return hex;
  const alpha = Math.round((Number(opacity) / 100) * 255).toString(16).padStart(2, "0");
  return expand(hex).slice(0, 7) + alpha;
}

function expand(hex: string): string {
  return hex.length === 4 ? `#${[...hex.slice(1)].map((digit) => digit + digit).join("")}` : hex;
}

function lookup<T>(table: Record<string, T>, value: string, name: string): T {
  if (!(value in table)) throw new Error(`Adler doesn't know the class "${name}"`);
  return table[value]!;
}
