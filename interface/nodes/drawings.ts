import { host } from "../core/host.ts";
import type { GraphLine, GraphView, GridView, InkTool } from "../core/native.ts";
import { createEffect } from "../core/signals.ts";
import { applyStyle, describe } from "./apply.ts";
import type { AccessibleProps, AdlerNode } from "./props.ts";
import { tone, type Color } from "./scheme.ts";
import type { Style } from "./style.ts";

export interface ImageProps extends AccessibleProps {
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  src: string | (() => string);
  fit?: "cover" | "contain";
  tint?: Color;
  /** Keeps the edges of pixel art sharp when it is shown larger than it was drawn. */
  pixelated?: boolean;
  onClick?: () => void;
}

export interface InkSample {
  x: number;
  y: number;
  pressure: number;
}

export interface InkProps {
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  tool: InkTool | (() => InkTool);
  eraser: number;
  onDrawn?: (stroke: number, samples: InkSample[]) => void;
  onErased?: (strokes: number[]) => void;
}

/** How many cells there is room for, and the size of one. */
export interface GridFit {
  columns: number;
  rows: number;
  cellWidth: number;
  cellHeight: number;
  /** How many pixels of the screen a pixel of the interface is. */
  scale: number;
}

export interface GridProps {
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  view: GridView | (() => GridView);
  onFit?: (fit: GridFit) => void;
}

export interface DrawnLine extends Omit<GraphLine, "color"> {
  color: Color;
}

export interface GraphProps {
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  view: () => Omit<GraphView, "lines"> & { lines: DrawnLine[] };
}

/** The screen of another system, which the program behind the interface draws and listens to. */
export interface ScreenProps {
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  source: number;
  /** Whether the screen should follow the size of this view. It does unless told otherwise. */
  fits?: boolean | (() => boolean);
  /** Pressing the screen gives it the keyboard and pointer, which it keeps until something else is pressed. */
  onHold?: (held: boolean) => void;
}

export function image(props: ImageProps): AdlerNode {
  const id = host.create();
  const { src, fit = "cover", tint = "", pixelated = false, onClick } = props;
  applyStyle(id, props);
  if (typeof src === "function" || typeof tint === "object") {
    createEffect(() => host.image(id, typeof src === "function" ? src() : src, fit, tone(tint), pixelated));
  } else {
    host.image(id, src, fit, tint, pixelated);
  }
  describe(id, props);
  if (onClick) host.on(id, "click", onClick);
  return { id };
}

export function ink(props: InkProps): AdlerNode {
  const id = host.create();
  const { tool, eraser, onDrawn, onErased } = props;
  applyStyle(id, props);
  if (typeof tool === "function") createEffect(() => host.ink(id, tool(), eraser));
  else host.ink(id, tool, eraser);
  if (onDrawn) {
    host.onInkDrawn(id, (stroke, numbers) => {
      const samples: InkSample[] = [];
      for (let index = 0; index + 2 < numbers.length; index += 3) {
        samples.push({ x: numbers[index]!, y: numbers[index + 1]!, pressure: numbers[index + 2]! });
      }
      onDrawn(stroke, samples);
    });
  }
  if (onErased) host.onInkErased(id, (strokes) => onErased(Array.from(strokes)));
  return { id };
}

export function grid(props: GridProps): AdlerNode {
  const id = host.create();
  const { view, onFit } = props;
  applyStyle(id, props);
  if (typeof view === "function") createEffect(() => host.grid(id, view()));
  else host.grid(id, view);
  if (onFit) host.handle(id, "fit", (columns, rows, cellWidth, cellHeight, scale) => onFit({ columns, rows, cellWidth, cellHeight, scale }));
  return { id };
}

export function screen(props: ScreenProps): AdlerNode {
  const id = host.create();
  const { source, fits = true, onHold } = props;
  applyStyle(id, props);
  if (typeof fits === "function") createEffect(() => host.screen(id, source, fits()));
  else host.screen(id, source, fits);
  if (onHold) host.handle(id, "hold", (held) => onHold(held === 1));
  return { id };
}

export function graph(props: GraphProps): AdlerNode {
  const id = host.create();
  applyStyle(id, props);
  createEffect(() => {
    const view = props.view();
    host.graph(id, { ...view, lines: view.lines.map((line) => ({ ...line, color: tone(line.color) })) });
  });
  return { id };
}

export function showInk(node: AdlerNode, strokes: number[], shown: boolean) {
  host.showInk(node.id, strokes, shown);
}
