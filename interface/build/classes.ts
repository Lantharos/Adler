import type { Color } from "../nodes/scheme.ts";
import type { Align, Length, Style, Surface } from "../nodes/style.ts";

export interface Theme {
  colors?: Record<string, Color>;
  /** Text sizes by name. Classes can then use no others. */
  text?: Record<string, number>;
  /** Corner radii by name. Classes can then use no others. */
  radii?: Record<string, number>;
}

const radii: Record<string, number> = { none: 0, sm: 2, "": 4, md: 6, lg: 8, xl: 12, "2xl": 16, "3xl": 24, full: 9999 };
const fontSizes: Record<string, number> = { xs: 12, sm: 14, base: 16, lg: 18, xl: 20, "2xl": 24, "3xl": 30, "4xl": 36 };
const fontWeights: Record<string, number> = {
  thin: 100,
  extralight: 200,
  light: 300,
  normal: 400,
  medium: 500,
  semibold: 600,
  bold: 700,
  extrabold: 800,
  black: 900,
};
const aligns: Record<string, Align> = {
  start: "start",
  center: "center",
  end: "end",
  stretch: "stretch",
  between: "between",
  around: "around",
  evenly: "evenly",
};
const CONTRAST_BORDER = 60;
const sides = { t: [0], r: [1], b: [2], l: [3], x: [1, 3], y: [0, 2], "": [0, 1, 2, 3] } as const;

const textAligns: Record<string, "start" | "center" | "end"> = { left: "start", start: "start", center: "center", right: "end", end: "end" };
const variants = { hover: "hover", active: "pressed", "group-hover": "groupHover", "group-active": "groupPressed", starting: "starting" } as const;
const insetSides = { inset: [0, 1, 2, 3], "inset-x": [1, 3], "inset-y": [0, 2], top: [0], right: [1], bottom: [2], left: [3] } as const;
const dimensionNames = { w: "width", h: "height", "min-w": "minWidth", "min-h": "minHeight", "max-w": "maxWidth", "max-h": "maxHeight" } as const;
const fixed: Record<string, Style> = {
  flex: { display: "flex" },
  grid: { display: "grid" },
  hidden: { display: "none" },
  "flex-row": { direction: "row" },
  "flex-col": { direction: "column" },
  "flex-wrap": { wrap: true },
  "flex-1": { grow: 1, shrink: 1, basis: 0 },
  grow: { grow: 1 },
  "grow-0": { grow: 0 },
  shrink: { shrink: 1 },
  "shrink-0": { shrink: 0 },
  "self-start": { self: "start" },
  "self-center": { self: "center" },
  "self-end": { self: "end" },
  "self-stretch": { self: "stretch" },
  border: { borderWidth: 1 },
  glass: { glass: true },
  lens: { lens: true },
  group: { group: true },
  absolute: { position: "absolute" },
  relative: { position: "relative" },
  "ease-release": { settle: "release" },
  "ease-thrown": { settle: "thrown" },
  "ease-arrive": { settle: "arrive" },
  "ease-follow": { settle: "follow" },
  "ease-smooth": { settle: "smooth" },
  truncate: { truncate: true },
  "truncate-middle": { truncate: "middle" },
  "tabular-nums": { tabular: true },
  "font-sans": { family: "sans" },
  "font-mono": { family: "mono" },
  "font-emoji": { family: "emoji" },
  "overflow-hidden": { clip: true },
};
const baseColors: Record<string, Color> = { transparent: "#00000000", white: "#ffffff", black: "#000000" };

export function compileClasses(classes: string, theme: Theme): Style {
  const style: Style = {};
  for (const name of classes.split(/\s+/).filter(Boolean)) {
    const colon = name.indexOf(":");
    if (colon >= 0 && name.indexOf(":", colon + 1) >= 0) {
      throw new Error(`Adler doesn't know the variant in "${name}"`);
    }
    const variant = colon >= 0 ? name.slice(0, colon) : "";
    const utility = colon >= 0 ? name.slice(colon + 1) : name;
    if (Object.hasOwn(variants, variant)) {
      applySurface((style[variants[variant as keyof typeof variants]] ??= {}), utility, theme, name);
    } else if (variant === "") {
      apply(style, utility, theme, name);
    } else {
      throw new Error(`Adler doesn't know the variant in "${name}"`);
    }
  }
  return style;
}

function applySurface(surface: Surface, utility: string, theme: Theme, name: string) {
  if (applyMotion(surface, utility, name)) return;
  const [prefix, value] = split(utility);
  if (prefix === "bg") surface.background = color(value, theme, name);
  else if (prefix === "border") surface.borderColor = color(value, theme, name, CONTRAST_BORDER);
  else if (prefix === "tint") surface.tint = color(value, theme, name);
  else throw new Error(`"${name}" can only change colors, transforms or opacity`);
}

function finiteNumber(value: string, name: string): number {
  if (value === "") throw new Error(`"${name}" needs a number`);
  const parsed = Number(value);
  if (!Number.isFinite(parsed)) throw new Error(`"${name}" needs a number`);
  return parsed;
}

function applyMotion(surface: Surface, utility: string, name: string): boolean {
  if (utility === "squeeze") {
    surface.squeeze = true;
    return true;
  }
  const negative = utility.startsWith("-");
  const [prefix, value] = split(negative ? utility.slice(1) : utility);
  const sign = negative ? -1 : 1;
  switch (prefix) {
    case "translate-x":
      surface.x = sign * length(value, name);
      return true;
    case "translate-y":
      surface.y = sign * length(value, name);
      return true;
    case "scale":
      surface.scale = value.startsWith("[") ? arbitrary(value, name) : finiteNumber(value, name) / 100;
      return true;
    case "rotate":
      surface.rotate = sign * degrees(value, name);
      return true;
    case "opacity":
      surface.opacity = value.startsWith("[") ? arbitrary(value, name) : finiteNumber(value, name) / 100;
      return true;
  }
  return false;
}

function apply(style: Style, utility: string, theme: Theme, name: string) {
  if (Object.hasOwn(fixed, utility)) {
    Object.assign(style, fixed[utility]);
    return;
  }
  if (applyMotion(style, utility, name)) return;
  const [prefix, value] = split(utility);
  if (Object.hasOwn(insetSides, prefix)) {
    const box = (style.inset ??= [null, null, null, null]);
    for (const side of insetSides[prefix as keyof typeof insetSides]) box[side] = length(value, name);
    return;
  }
  const spacing = /^([pm])([trblxy]?)$/.exec(prefix);
  if (spacing) {
    const key = spacing[1] === "p" ? "padding" : "margin";
    const box = (style[key] ??= [0, 0, 0, 0]);
    for (const side of sides[spacing[2] as keyof typeof sides]) box[side] = length(value, name);
    return;
  }
  switch (prefix) {
    case "gap":
      style.gap = length(value, name);
      return;
    case "w":
    case "h":
    case "min-w":
    case "min-h":
    case "max-w":
    case "max-h":
      style[dimensionNames[prefix]] = size(value, name);
      return;
    case "basis":
      style.basis = size(value, name);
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
    case "origin":
      style.origin = origin(value, name);
      return;
    case "delay":
      style.delay = value.startsWith("[") ? milliseconds(value, name) : finiteNumber(value, name);
      return;
    case "rounded":
      if (theme.radii) style.radius = named(theme.radii, value, name);
      else style.radius = value.startsWith("[") ? arbitrary(value, name) : lookup(radii, value, name);
      return;
    case "bg":
      style.background = color(value, theme, name);
      return;
    case "tint":
      style.tint = color(value, theme, name);
      return;
    case "font":
      if (value.startsWith("[")) {
        if (!value.endsWith("]") || value.length <= 2) throw new Error(`"${name}" needs a font family`);
        style.fontFamily = value.slice(1, -1).replaceAll("_", " ");
      } else style.fontWeight = lookup(fontWeights, value, name);
      return;
    case "text":
      if (Object.hasOwn(textAligns, value)) style.textAlign = textAligns[value];
      else if (theme.text && (Object.hasOwn(theme.text, value) || isTextSize(value))) style.fontSize = named(theme.text, value, name);
      else if (isTextSize(value)) style.fontSize = fontSizes[value] ?? arbitrary(value, name);
      else style.color = color(value, theme, name);
      return;
    case "tracking":
      style.tracking = ems(value, name);
      return;
    case "leading":
      style.lineHeight = value === "none" ? 1 : arbitrary(value, name);
      return;
    case "border":
      if (/^\d+$/.test(value)) style.borderWidth = Number(value);
      else if (value.startsWith("[") && value.endsWith("px]")) style.borderWidth = arbitrary(value, name);
      else style.borderColor = color(value, theme, name, CONTRAST_BORDER);
      return;
  }
  throw new Error(`Adler doesn't know the class "${name}"`);
}

const isTextSize = (value: string) => Object.hasOwn(fontSizes, value) || /^\[\d+(\.\d+)?px\]$/.test(value);

function named(scale: Record<string, number>, value: string, name: string): number {
  if (!Object.hasOwn(scale, value)) throw new Error(`"${name}" isn't in the theme, which has ${Object.keys(scale).join(", ")}`);
  return scale[value]!;
}

function split(utility: string): [string, string] {
  const bracket = utility.indexOf("-[");
  if (bracket >= 0) return [utility.slice(0, bracket), utility.slice(bracket + 1)];
  const known = /^(min-w|min-h|max-w|max-h|translate-x|translate-y|inset-x|inset-y|[a-z]+)(?:-(.+))?$/.exec(utility);
  return known ? [known[1]!, known[2] ?? ""] : [utility, ""];
}

function size(value: string, name: string): Length {
  if (value === "full") return "100%";
  if (value === "auto") return "auto";
  const fraction = /^(\d+)\/(\d+)$/.exec(value);
  if (fraction) {
    const denominator = Number(fraction[2]);
    if (denominator === 0) throw new Error(`"${name}" divides by zero`);
    return `${(Number(fraction[1]) / denominator) * 100}%`;
  }
  return length(value, name);
}

function length(value: string, name: string): number {
  if (value.startsWith("[")) return arbitrary(value, name);
  if (value === "px") return 1;
  const steps = Number(value);
  if (value === "" || !Number.isFinite(steps)) throw new Error(`"${name}" needs a size`);
  return steps * 4;
}

function arbitrary(value: string, name: string): number {
  const pixels = /^\[(\d+(?:\.\d+)?)(?:px)?\]$/.exec(value);
  if (!pixels) throw new Error(`"${name}" takes a size in pixels`);
  return Number(pixels[1]);
}

function ems(value: string, name: string): number {
  const spacing = /^\[(-?\d*\.?\d+)em\]$/.exec(value);
  if (!spacing) throw new Error(`"${name}" takes a spacing in em`);
  return Number(spacing[1]);
}

function degrees(value: string, name: string): number {
  const angle = /^(?:\[(-?\d+(?:\.\d+)?)deg\]|(\d+))$/.exec(value);
  if (!angle) throw new Error(`"${name}" takes an angle in degrees`);
  return Number(angle[1] ?? angle[2]);
}

function milliseconds(value: string, name: string): number {
  const time = /^\[(\d+(?:\.\d+)?)ms\]$/.exec(value);
  if (!time) throw new Error(`"${name}" takes a time in milliseconds`);
  return Number(time[1]);
}

function origin(value: string, name: string): [number, number] {
  if (value === "center") return [0.5, 0.5];
  const point = /^\[(\d+(?:\.\d+)?)%_(\d+(?:\.\d+)?)%\]$/.exec(value);
  if (!point) throw new Error(`"${name}" takes a point in percent`);
  return [Number(point[1]) / 100, Number(point[2]) / 100];
}

function color(value: string, theme: Theme, name: string, clearest = 0): Color {
  const [base, opacity] = value.split("/") as [string, string | undefined];
  let found: Color | undefined;
  if (base.startsWith("[#")) {
    if (!base.endsWith("]")) throw new Error(`"${name}" names no color`);
    found = base.slice(1, -1);
  } else if (theme.colors && Object.hasOwn(theme.colors, base)) {
    found = theme.colors[base];
  } else if (Object.hasOwn(baseColors, base)) {
    found = baseColors[base];
  }
  if (found === undefined) throw new Error(`"${name}" names no color`);
  if (typeof found === "string") return withOpacity(found, opacity, name);
  if (opacity === undefined && found.role) return found;
  const clear = opacity === undefined ? undefined : String(Math.max(finiteNumber(opacity, name), clearest));
  return {
    light: withOpacity(found.light, opacity, name),
    dark: withOpacity(found.dark, opacity, name),
    ...(found.lightContrast ? { lightContrast: withOpacity(found.lightContrast, clear, name) } : {}),
    ...(found.darkContrast ? { darkContrast: withOpacity(found.darkContrast, clear, name) } : {}),
  };
}

function withOpacity(hex: string, opacity: string | undefined, name: string): string {
  if (!/^#([0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(hex)) throw new Error(`"${name}" names no color`);
  if (opacity === undefined) return hex;
  const percent = finiteNumber(opacity, name);
  if (percent < 0 || percent > 100) throw new Error(`"${name}" opacity must be between 0 and 100`);
  const alpha = Math.round((percent / 100) * 255).toString(16).padStart(2, "0");
  return expand(hex).slice(0, 7) + alpha;
}

function expand(hex: string): string {
  return hex.length === 4 ? `#${[...hex.slice(1)].map((digit) => digit + digit).join("")}` : hex;
}

function lookup<T>(table: Record<string, T>, value: string, name: string): T {
  if (!Object.hasOwn(table, value)) throw new Error(`Adler doesn't know the class "${name}"`);
  return table[value]!;
}
