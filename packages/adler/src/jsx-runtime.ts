import { host, type GraphLine, type GraphView, type GridView, type InkTool, type Key, type LayerPlace, type Span } from "./host.ts";
import { adopt, isText } from "./children.ts";
import { addGroup, addReveal, addStop, focusEnabled, openLayer, setMark, type Stop } from "./focus.ts";
import { resolve, tone, toned, type Color } from "./scheme.ts";
import { createEffect, untrack } from "./signals.ts";
import type { Style } from "./style.ts";

export interface AdlerNode {
  readonly id: number;
}

export type Child = AdlerNode | string | number | boolean | null | undefined | (() => Child) | Child[];

export interface Drag {
  start?(x: number, y: number, width: number, height: number): void;
  move?(dx: number, dy: number): void;
  end?(velocityX: number, velocityY: number): void;
  cancel?(): void;
}

export interface Files {
  hover?(over: boolean): void;
  drop(uris: string[], x: number, y: number, internal: boolean): void;
}

export interface GivenFiles {
  uris: string[];
  icon?: string;
}

export interface Accessibility {
  role?: "button" | "checkbox" | "switch" | "heading" | "image" | "link" | "list" | "listitem" | "menuitem" | "slider" | "group" | "label" | "textbox" | "radio" | "dialog" | "menu" | "progress";
  label?: string;
  /** What a slider, field or progress bar shows. */
  value?: string;
  checked?: boolean;
  disabled?: boolean;
  hidden?: boolean;
}

interface AccessibleProps {
  accessibility?: Accessibility | (() => Accessibility);
}

const INTERACTIVE = new Set<Accessibility["role"]>(["button", "checkbox", "switch", "link", "menuitem", "slider", "textbox", "radio"]);

function describe(id: number, props: AccessibleProps, stop?: Stop) {
  const info = props.accessibility;
  if (!info) return;
  const apply = (a: Accessibility) => {
    if (stop) {
      stop.interactive = INTERACTIVE.has(a.role) || !!stop.onKey;
      stop.disabled = !!a.disabled;
      stop.checked = !!a.checked;
    }
    host.accessibility(id, a.role ?? "", a.label ?? "", !!a.disabled, a.checked === undefined ? -1 : Number(a.checked), !!a.hidden, !!stop?.interactive, a.value ?? "");
  };
  if (typeof info === "function") createEffect(() => apply(info()));
  else apply(info);
}

export interface PointerInput {
  action: "move" | "press" | "release" | "cancel";
  /** The one pressed or let go of. */
  button?: "left" | "middle" | "right";
  x: number;
  y: number;
}

export interface ViewProps extends AccessibleProps {
  popupTarget?: string;
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  /** The span is the one of `spans` that was clicked. */
  onClick?: (span?: number) => void;
  onMiddleClick?: () => void;
  onDrag?: Drag;
  smoothScroll?: boolean;
  /** Only takes scrolling that goes sideways, and leaves the rest to the view around it. */
  sideways?: boolean;
  /** `notches` says how far a mouse wheel turned, and is 0 on a touchpad. */
  onScroll?: (delta: number, sideways: number, notches: number) => void;
  onMenu?: (x: number, y: number) => void;
  onMove?: (x: number, y: number) => void;
  /** Takes the mouse with all its buttons for itself, also outside this view while one is held. */
  onPointer?: (event: PointerInput) => void;
  onHover?: (hovered: boolean) => void;
  /** Which of the `spans` of a clickable text the pointer is on. */
  onSpanHover?: (span: number | undefined) => void;
  onFiles?: Files;
  givesFiles?: () => GivenFiles;
  onVisibility?: (visible: boolean) => void;
  onLayout?: (width: number, height: number) => void;
  placed?: boolean;
  represents?: number[];
  /** Whether Tab and the arrow keys reach this control. Clickable controls with a role are reachable on their own. */
  focusable?: boolean;
  /** One Tab stop for everything inside, with the arrow keys moving between its controls. */
  focusGroup?: boolean;
  /** Keeps the focus inside while this view is on screen, and gives it back afterwards. */
  focusScope?: boolean;
  /** Draws the focus ring of the control this is in around this view. `false` on the control itself leaves it without one. */
  focusRing?: boolean | (() => boolean);
  /** A field that needs Enter, Space and the arrow keys for itself. */
  typing?: boolean;
  onFocus?: (focused: boolean) => void;
  /** Keys pressed while this control has the focus. Return `true` for the ones it used. */
  onFocusKey?: (key: Key) => boolean | void;
  /** Scrolls what lies between these distances from this view's top into sight. */
  onReveal?: (top: number, bottom: number) => void;
  /** The text of this view in pieces that can look different. Takes the place of its children. */
  spans?: TextSpan[] | (() => TextSpan[]);
  /** Lets the text in this view be selected, marked in this color. */
  selectable?: Color | (() => Color);
  children?: Child;
}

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

export const fluidCloseMs = 255;

export interface PopupProps {
  onHover?: (hovered: boolean) => void;
  fluidShape?: "drop" | "sheet";
  fluid?: boolean | (() => boolean | number);
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  side?: "top" | "bottom" | "left" | "right" | "center";
  align?: "start" | "center" | "end";
  gap?: number;
  shift?: number;
  fromCenter?: boolean;
  grab?: boolean;
  onKey?: (key: Key) => void;
  onParentPress?: (target?: string) => void;
  onClose?: () => void;
  children?: Child;
}

export interface DecorationProps {
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  toplevel: number;
  onMenu?: (x: number, y: number) => void;
  children?: Child;
}

export interface SheetProps {
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  toplevel: number;
  top?: number | (() => number);
  onKey?: (key: Key) => void;
  onColor?: (color: [number, number, number]) => void;
  children?: Child;
}

export interface PreviewProps {
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  toplevel: number;
}

export interface CoverProps {
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  output: number;
  children?: Child;
}

export interface LayerProps {
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  place: LayerPlace | (() => LayerPlace);
  onKey?: (key: Key) => void;
  onBlur?: () => void;
  children?: Child;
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

export interface TextSpan extends Omit<Span, "color"> {
  color?: Color;
}

type Component<P> = (props: P) => Child;

export declare namespace JSX {
  type Element = Child;
  interface IntrinsicElements {
    view: ViewProps;
    image: ImageProps;
    popup: PopupProps;
    decoration: DecorationProps;
    cover: CoverProps;
    preview: PreviewProps;
    layer: LayerProps;
    sheet: SheetProps;
    ink: InkProps;
    grid: GridProps;
    graph: GraphProps;
    screen: ScreenProps;
  }
  interface ElementChildrenAttribute {
    children: {};
  }
}

export function jsx<P>(type: keyof JSX.IntrinsicElements | Component<P>, props: P): Child {
  if (typeof type === "function") return untrack(() => type(props));
  if (type === "image") return image(props as ImageProps);
  if (type === "popup") return popup(props as PopupProps);
  if (type === "decoration") return decoration(props as DecorationProps);
  if (type === "cover") return cover(props as CoverProps);
  if (type === "preview") return preview(props as PreviewProps);
  if (type === "layer") return layer(props as LayerProps);
  if (type === "sheet") return sheet(props as SheetProps);
  if (type === "ink") return ink(props as InkProps);
  if (type === "grid") return grid(props as GridProps);
  if (type === "graph") return graph(props as GraphProps);
  if (type === "screen") return screen(props as ScreenProps);
  return view(props as ViewProps);
}

export { jsx as jsxs, jsx as jsxDEV };

export function Fragment(props: { children?: Child }): Child {
  return props.children;
}

function applyStyle(id: number, { classes, style: own }: { classes?: Style; style?: Style | (() => Style) }) {
  const style = classes && own ? withClasses(classes, own) : (own ?? classes);
  if (typeof style === "function") createEffect(() => host.style(id, resolve(style())));
  else if (style && toned(style)) createEffect(() => host.style(id, resolve(style)));
  else if (style) host.style(id, style);
}

function withClasses(classes: Style, style: Style | (() => Style)): Style | (() => Style) {
  return typeof style === "function" ? () => ({ ...classes, ...style() }) : { ...classes, ...style };
}

function view(props: ViewProps): AdlerNode {
  const id = host.create();
  const { onClick, onMiddleClick, onDrag, onScroll, onMenu, onMove, onHover, onFiles, givesFiles, onLayout, onVisibility, represents, children } = props;
  applyStyle(id, props);
  describe(id, props, focusEnabled() ? listenToFocus(id, props) : undefined);
  if (onClick) host.on(id, "click", onClick);
  if (props.popupTarget) host.popupTarget(id, props.popupTarget);
  if (onMiddleClick) host.on(id, "middleclick", onMiddleClick);
  if (onDrag) listenToDrag(id, onDrag);
  if (onScroll) {
    host.on(id, "scroll", onScroll);
    if (props.smoothScroll) host.listen(id, "smoothScroll");
    if (props.sideways) host.listen(id, "sideways");
  }
  if (onMenu) host.on(id, "menu", onMenu);
  if (onMove) host.on(id, "move", onMove);
  if (props.onPointer) listenToPointer(id, props.onPointer);
  if (onHover) host.on(id, "hover", (entered) => onHover(entered === 1));
  if (onFiles) host.takeFiles(id, (over) => onFiles.hover?.(over), onFiles.drop);
  if (givesFiles) host.giveFiles(id, givesFiles);
  if (onVisibility) host.on(id, "visibility", (shown) => onVisibility(shown === 1));
  if (onLayout) host.on(id, "layout", onLayout);
  if (props.placed) host.listen(id, "place");
  represents?.forEach((toplevel) => host.represent(id, toplevel));
  if (props.onSpanHover) host.handle(id, "spanhover", (span) => props.onSpanHover!(span < 0 ? undefined : span));
  if (props.selectable) markSelectable(id, props.selectable);
  if (props.spans) spell(id, props.spans);
  else if (isText(children)) host.text(id, String(children));
  else adopt(id, children);
  if (props.focusScope && focusEnabled()) openLayer(id, true);
  return { id };
}

function markSelectable(id: number, color: Color | (() => Color)) {
  if (typeof color === "string") host.selectable(id, color);
  else createEffect(() => host.selectable(id, tone(typeof color === "function" ? color() : color)));
}

function spell(id: number, spans: TextSpan[] | (() => TextSpan[])) {
  createEffect(() => {
    const read = typeof spans === "function" ? spans() : spans;
    host.richText(id, read.map((span) => ({ ...span, color: span.color && tone(span.color) })));
  });
}

function listenToFocus(id: number, props: ViewProps): Stop | undefined {
  if (props.focusGroup) addGroup(id);
  const { focusRing } = props;
  if (typeof focusRing === "function") createEffect(() => setMark(id, focusRing()));
  else if (focusRing) setMark(id, true);
  if (props.onReveal) addReveal(id, props.onReveal);
  if (props.focusable === false || !props.accessibility || !(props.onClick || props.onFocus || props.onFocusKey)) return;
  const stop: Stop = {
    interactive: false,
    disabled: false,
    checked: false,
    typing: !!props.typing,
    ring: props.focusRing !== false && !props.typing,
    onKey: props.onFocusKey,
    onFocus: props.onFocus,
  };
  addStop(id, stop);
  return stop;
}

const ACTIONS = ["move", "press", "release", "cancel"] as const;
const BUTTONS = ["left", "middle", "right"] as const;

function listenToPointer(id: number, listener: (event: PointerInput) => void) {
  host.on(id, "pointer", (action, button, x, y) => {
    const pressing = action === 1 || action === 2;
    listener({ action: ACTIONS[action]!, button: pressing ? BUTTONS[button] : undefined, x, y });
  });
}

function listenToDrag(id: number, drag: Drag) {
  host.listen(id, "drag");
  if (drag.start) host.handle(id, "dragstart", drag.start);
  if (drag.move) host.handle(id, "dragmove", drag.move);
  const { end, cancel } = drag;
  if (end) host.handle(id, "dragend", end);
  if (cancel) host.handle(id, "dragcancel", cancel);
  else if (end) host.handle(id, "dragcancel", () => end(0, 0));
}

function popup(props: PopupProps): AdlerNode {
  const id = host.create();
  const { side = "bottom", align = "center", gap = 0, shift = 0, fromCenter = false, grab = true, onClose, onHover, children } = props;
  const { fluid } = props;
  const margin = fluid === undefined ? 0 : 8;
  const overlap = margin && gap > 0 ? 2 : 0;
  const place = (open?: boolean | number) => host.popup(id, side, align, gap, overlap, margin, shift, fromCenter, grab, !!props.onParentPress, props.fluidShape === "sheet", open);
  if (typeof fluid === "function") createEffect(() => place(fluid()));
  else place(fluid);
  if (margin) {
    const edge = { top: 2, bottom: 0, left: 1, right: 3, center: 0 }[side];
    const pad = (base: Style): Style => {
      const padding: NonNullable<Style["padding"]> = base.padding ? [...base.padding] : [0, 0, 0, 0];
      for (let i = 0; i < padding.length; i++) padding[i]! += margin;
      if (overlap) padding[edge]! += gap + overlap;
      return { ...base, padding };
    };
    const own = props.style;
    if (typeof own === "function") {
      applyStyle(id, { style: () => pad({ ...props.classes, ...own() }) });
    } else {
      applyStyle(id, { style: pad({ ...props.classes, ...own }) });
    }
  } else applyStyle(id, props);
  if (onHover) host.on(id, "hover", (entered) => onHover(entered === 1));
  if (props.onParentPress) host.onParentPress(id, props.onParentPress);
  if (onClose) host.handle(id, "close", onClose);
  if (props.onKey) host.onSurfaceKey(id, props.onKey, true);
  adopt(id, children);
  if (grab && focusEnabled()) openLayer(id, false);
  return { id };
}

function decoration(props: DecorationProps): AdlerNode {
  const id = host.create();
  const { toplevel, onMenu, children } = props;
  host.decoration(id, toplevel);
  applyStyle(id, props);
  if (onMenu) host.handle(id, "menu", onMenu);
  adopt(id, children);
  return { id };
}

function sheet(props: SheetProps): AdlerNode {
  const id = host.create();
  const { toplevel, top = 0, onKey, onColor, children } = props;
  if (typeof top === "function") createEffect(() => host.sheet(id, toplevel, top()));
  else host.sheet(id, toplevel, top);
  if (onKey) host.onSurfaceKey(id, onKey);
  if (onColor) host.handle(id, "color", (red, green, blue) => onColor([red, green, blue]));
  applyStyle(id, props);
  adopt(id, children);
  return { id };
}

function cover(props: CoverProps): AdlerNode {
  const id = host.create();
  const { output, children } = props;
  host.cover(id, output);
  applyStyle(id, props);
  adopt(id, children);
  return { id };
}

function layer(props: LayerProps): AdlerNode {
  const id = host.create();
  const { place, children } = props;
  if (typeof place === "function") createEffect(() => host.layer(id, place()));
  else host.layer(id, place);
  if (props.onKey) host.onSurfaceKey(id, props.onKey);
  if (props.onBlur) host.handle(id, "blur", props.onBlur);
  applyStyle(id, props);
  adopt(id, children);
  return { id };
}

function preview(props: PreviewProps): AdlerNode {
  const id = host.create();
  host.preview(id, props.toplevel);
  applyStyle(id, props);
  return { id };
}

function image(props: ImageProps): AdlerNode {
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

function ink(props: InkProps): AdlerNode {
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

function grid(props: GridProps): AdlerNode {
  const id = host.create();
  const { view, onFit } = props;
  applyStyle(id, props);
  if (typeof view === "function") createEffect(() => host.grid(id, view()));
  else host.grid(id, view);
  if (onFit) host.handle(id, "fit", (columns, rows, cellWidth, cellHeight, scale) => onFit({ columns, rows, cellWidth, cellHeight, scale }));
  return { id };
}

function screen(props: ScreenProps): AdlerNode {
  const id = host.create();
  const { source, fits = true, onHold } = props;
  applyStyle(id, props);
  if (typeof fits === "function") createEffect(() => host.screen(id, source, fits()));
  else host.screen(id, source, fits);
  if (onHold) host.handle(id, "hold", (held) => onHold(held === 1));
  return { id };
}

function graph(props: GraphProps): AdlerNode {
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
