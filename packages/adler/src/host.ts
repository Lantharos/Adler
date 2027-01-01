import { attempt, notify } from "./attempt.ts";
import { dropStop, focusedKey, moveFocus, pointed, tabKey } from "./focus.ts";
import type { Style } from "./style.ts";
import type { InputSource, ListedProperty } from "./inputs.ts";

const enum Op {
  Create = 0,
  Style = 1,
  Text = 2,
  Append = 3,
  Insert = 4,
  Remove = 5,
  Mount = 6,
  Listen = 7,
  Image = 8,
  Represent = 9,
  Popup = 10,
  Decoration = 11,
  Cover = 12,
  Preview = 13,
  Layer = 14,
  Sheet = 15,
  Ink = 16,
  ShowInk = 17,
  Accessibility = 18,
  Focus = 19,
  Square = 20,
  RichText = 21,
  Selectable = 22,
  SelectAll = 23,
  Grid = 24,
  Graph = 25,
  Screen = 26,
}

export interface InkPen {
  color: string;
  width: number;
  opacity?: number;
  pressure?: boolean;
  beneath?: boolean;
}

/** A piece of a text that looks different from the rest, or can be clicked on its own. */
export interface Span {
  text: string;
  weight?: number;
  color?: string;
  mono?: boolean;
  italic?: boolean;
}

export type InkTool = InkPen | "eraser" | null;

/** Which text in cells to show, and how. */
export interface GridView {
  /** The number the program gives its text under. */
  source: number;
  fontFamily?: string;
  fontSize: number;
  lineHeight?: number;
  caret?: "solid" | "hollow" | "hidden";
}

/** A line through numbers, from the oldest to the newest. */
export interface GraphLine {
  /** What is null leaves a gap. */
  values: ArrayLike<number | null>;
  color: string;
  /** How strongly the color fills what is under the line, from 0 to 1. */
  fill?: number;
}

/** Numbers that keep arriving, drawn as lines. */
export interface GraphView {
  /** The first is on top. */
  lines: GraphLine[];
  /** How many values there is room for. */
  points: number;
  /** The value at the top. */
  most: number;
  /** How many values ever arrived, by which the lines know how far to slide. */
  count: number;
  width?: number;
  /** Whether the lines slide along as values arrive. */
  slides?: boolean;
}

export type Edge = "top" | "right" | "bottom" | "left";

const EDGE_BITS: Record<Edge, number> = { top: 1, bottom: 2, left: 4, right: 8 };

export interface LayerPlace {
  output?: number;
  level?: "background" | "bottom" | "top" | "overlay";
  anchor?: Edge[];
  width: number;
  height: number;
  exclusiveZone?: number;
  overLock?: boolean;
  boardNote?: number;
  margin?: [number, number, number, number];
  input?: boolean;
  passive?: [number, number, number, number];
  keyboard?: "none" | "onDemand" | "exclusive";
}

export interface Key {
  key: string;
  text: string | null;
  /** Which key it is on the keyboard, whatever the layout, as the kernel numbers them. */
  code: number;
  /** What the key types without any modifiers. */
  base: string | null;
  shift: boolean;
  ctrl: boolean;
  alt: boolean;
  logo: boolean;
  pressed: boolean;
  repeat: boolean;
}

export interface Screen {
  width: number;
  height: number;
}

export interface Output extends Screen {
  x: number;
  y: number;
  id: number;
  main: boolean;
  name: string;
  description: string;
}

export interface AppAction {
  id: string;
  name: string;
}

export interface AppInfo {
  id: string;
  name: string;
  genericName: string;
  description: string;
  keywords: string[];
  actions: AppAction[];
  icon: string;
  file: string;
  launchable: boolean;
  opensFiles: boolean;
  categories: string[];
}

export interface Toplevel {
  id: number;
  identifier: string;
  title: string;
  appId: string;
  name: string;
  icon: string;
  windowIcon: string;
  activated: boolean;
  minimized: boolean;
  decorated: boolean;
  maximized: boolean;
  alwaysOnTop: boolean;
  urgent: boolean;
  x11: boolean;
  enlarged: boolean;
  output: number;
  fullscreen: boolean;
  game: boolean;
  notResponding: boolean;
  sticky: boolean;
  workspace: number | null;
  displays: Direction[];
  tileable: boolean;
  workArea: Omit<Place, "output"> | null;
  interaction: (Omit<Place, "output"> & { edges: number; columns: number; rows: number }) | null;
  place: Place | null;
  pid: number | null;
}

export type Direction = "up" | "down" | "left" | "right";

export interface Workspaces {
  count: number;
  active: number;
}

export interface Place {
  output: number;
  x: number;
  y: number;
  width: number;
  height: number;
}

export type ToplevelAction = "move" | "resize" | "float" | "park" | `${"tile" | "snap"}:${number},${number},${number},${number}` | "activate" | "minimize" | "maximize" | "unmaximize" | "alwaysOnTop" | "notAlwaysOnTop" | "close" | "wait" | "forceQuit" | "sticky" | "notSticky" | `workspace:${number}` | `display:${Direction}`;

interface Native {
  flush(ops: unknown[]): void;
  log(message: string): void;
  failed(error: unknown): void;
  toplevel(id: number, action: ToplevelAction): void;
  app(appId: string): AppInfo;
  appRunning(program: string): string | null;
  apps(): AppInfo[];
  appLanguage(tag: string): void;
  symbol(name: string): string;
  windowAction(action: "move" | "minimize" | "toggle-maximize"): void;
  quit(): void;
  spawn(command: string[]): void;
  run(command: string[]): void;
  post(topic: string, json: string): void;
  layer(width: number | null, height?: number, exclusiveZone?: number, top?: number, right?: number, bottom?: number, left?: number): void;
  launch(appId: string, uris: string[], action?: string): void;
  open(uri: string): void;
  giveFiles(uris: string[], icon?: string): void;
  copyText(text: string): void;
  copyFiles(uris: string[], cut: boolean): void;
  paste(id: number, files: boolean): void;
  editText(caretNode: number, text?: string, caret?: number, anchor?: number, secret?: boolean): void;
  copyFile(path: string, mime: string): void;
  forgetImage(source: string): void;
  revealSession(): void;
  focusLayer(id: number): void;
  cursor(shape: string): void;
  refreshHover(): void;
  measureToplevels(): void;
  activateInputSource(index: number): void;
  activateInputProperty(key: string, checked: boolean): void;
  timer(milliseconds: number): number;
  cancelTimer(id: number): void;
  timeZoneChanged(): void;
  shortcut(id: number, accelerator: string, unmaskable: boolean, lockScreen: boolean, repeats: boolean): void;
  idle(id: number, milliseconds: number): void;
  unwatchIdle(id: number): void;
  overlap(id: number, output: number, x: number, y: number, width: number, height: number): void;
  unwatchOverlap(id: number): void;
  peek(mode: number): void;
  swipe(id: number, fingers: number, vertical: boolean): void;
  releaseSwipe(id: number): void;
  slideWorkspaces(position: number): void;
  settleWorkspaces(index: number, velocity: number): void;
  workspace(index: number): void;
  stepWorkspace(steps: number): void;
  consumeHeld(id: number, serial: number): void;
  unbindShortcut(id: number): void;
  inhibitShortcuts(on: boolean): void;
  textScale(scale: number): void;
  measureText(text: string, style: Style, maxWidth?: number): Measured;
  places(): number[];
}

export interface Measured {
  width: number;
  height: number;
  inkX: number;
  inkY: number;
  inkWidth: number;
  inkHeight: number;
}

declare global {
  var adler: Native & {
    requestClose(): void;
    feeds: Record<string, unknown>;
    dispatch(node: number, event: string, ...args: number[]): void;
    inkDrawn(node: number, stroke: number, numbers: Float32Array): void;
    inkErased(node: number, strokes: Uint32Array): void;
    files(node: number, uris: string[], x: number, y: number, internal: boolean): void;
    key(key: Key & { root: number }): void;
    scroll(delta: number, sideways: number): void;
    appsChanged(): void;
    toplevels(changed: (Pick<Toplevel, "id"> & Partial<Toplevel>)[], order: number[] | null): void;
    launching(appIds: string[]): void;
    screen(width: number, height: number): void;
    outputs(outputs: Output[]): void;
    pasted(id: number, mime: string, data: string): void;
    selected(text: string): void;
    composed(before: number, after: number, commit: string, preedit: string, start?: number, end?: number): void;
    emit(topic: string, value: unknown): void;
    fire(timers: number[]): void;
    shortcutEvent(id: number, phase: "pressed" | "released" | "cancelled", output: string | undefined, serial: number): void;
    lockKeys(capsLock: boolean, numLock: boolean): void;
    displaysEvent(on: boolean): void;
    windowFocusEvent(focused: boolean): void;
    windowShownEvent(shown: boolean): void;
    workspacesEvent(count: number, active: number): void;
    swipeEvent(id: number, phase: "begin" | "update" | "end" | "cancel", progress: number, velocity: number): void;
    motionEvent(motion: "full" | "reduced" | "off"): void;
    workspacePointedEvent(active: number, count: number): void;
    idleEvent(id: number, idled: boolean): void;
    overlapEvent(id: number, windows: [number, number, number, number][]): void;
    inputModeEvent(touch: boolean, tablet: boolean, keyboard: boolean, pen: boolean): void;
    inputSourcesEvent(sources: InputSource[], current: number, properties: ListedProperty[]): void;
    modifiersEvent(shift: boolean, ctrl: boolean, alt: boolean, logo: boolean): void;
  };
}

let ops: unknown[] = [];
let scheduled = false;
let nextId = 1;
type Handler = (...args: number[]) => void;
export type Listener = "click" | "middleclick" | "drag" | "scroll" | "smoothScroll" | "sideways" | "menu" | "move" | "hover" | "files" | "givefiles" | "layout" | "visibility" | "place" | "pointer";

const popupTargets = new Map<number, string>();
const handlers = new Map<number, Map<string, Handler>>();
const inkDrawnHandlers = new Map<number, (stroke: number, numbers: Float32Array) => void>();
const inkErasedHandlers = new Map<number, (strokes: Uint32Array) => void>();
const fileHandlers = new Map<number, (uris: string[], x: number, y: number, internal: boolean) => void>();
const listening = new Map<number, Set<Listener>>();
const children = new Map<number, Set<number>>();
const parents = new Map<number, number>();
const keyListeners = new Set<(key: Key) => boolean | void>();
const releaseListeners = new Set<(key: Key) => void>();
const surfaceKeyListeners = new Map<number, { listener: (key: Key) => void; exclusive: boolean }>();
const scrollListeners = new Set<(delta: number, sideways: number) => void>();

const logLine = (...parts: unknown[]) => adler.log(parts.map(String).join(" "));
globalThis.console = { log: logLine, warn: logLine, error: logLine } as Console;
adler.dispatch = (node, event, ...args) => {
  if (event === "click") pointed(node);
  else if (event === "focus") return moveFocus(node, true);
  handlers.get(node)?.get(event)?.(...args);
};
adler.inkDrawn = (node, stroke, numbers) => inkDrawnHandlers.get(node)?.(stroke, numbers);
adler.inkErased = (node, strokes) => inkErasedHandlers.get(node)?.(strokes);
adler.files = (node, uris, x, y, internal) => fileHandlers.get(node)?.(uris, x, y, internal);
adler.key = ({ root, ...key }) => {
  const surface = surfaceKeyListeners.get(root);
  if (!surface?.exclusive) {
    if (attempt(focusedKey, key, root)) return;
    if (!notify(key.pressed ? keyListeners : releaseListeners, key) && key.pressed) tabKey(key, root);
  }
  const focused = key.pressed && surfaceKeyListeners.get(root);
  if (focused) focused.listener(key);
};
adler.scroll = (delta, sideways) => notify(scrollListeners, delta, sideways);

function scheduleFlush() {
  if (!scheduled) {
    scheduled = true;
    Promise.resolve().then(flush);
  }
}

function adopt(parent: number, child: number) {
  const previous = parents.get(child);
  if (previous !== undefined && previous !== parent) children.get(previous)?.delete(child);
  let siblings = children.get(parent);
  if (!siblings) children.set(parent, (siblings = new Set()));
  siblings.add(child);
  parents.set(child, parent);
}

function forget(id: number) {
  children.get(id)?.forEach(forget);
  children.delete(id);
  parents.delete(id);
  popupTargets.delete(id);
  handlers.delete(id);
  inkDrawnHandlers.delete(id);
  inkErasedHandlers.delete(id);
  surfaceKeyListeners.delete(id);
  fileHandlers.delete(id);
  listening.delete(id);
  dropStop(id);
}

function flush() {
  scheduled = false;
  const batch = ops;
  ops = [];
  adler.flush(batch);
}

export const host = {
  create(): number {
    const id = nextId++;
    ops.push(Op.Create, id);
    scheduleFlush();
    return id;
  },
  style(id: number, style: Style) {
    ops.push(Op.Style, id, style);
    scheduleFlush();
  },
  text(id: number, content: string) {
    ops.push(Op.Text, id, content);
    scheduleFlush();
  },
  richText(id: number, spans: Span[]) {
    ops.push(Op.RichText, id, spans);
    scheduleFlush();
  },
  selectable(id: number, color: string) {
    ops.push(Op.Selectable, id, color);
    scheduleFlush();
  },
  grid(id: number, view: GridView) {
    ops.push(Op.Grid, id, view.source, view.fontFamily ?? "", view.fontSize, view.lineHeight ?? 1.3, view.caret ?? "solid");
    scheduleFlush();
  },
  screen(id: number, source: number, fits: boolean) {
    ops.push(Op.Screen, id, source, fits);
    scheduleFlush();
  },
  graph(id: number, view: GraphView) {
    ops.push(Op.Graph, id, view.points, view.most, view.count, view.width ?? 1.75, view.slides ?? true, view.lines.length);
    for (const { values, color, fill } of view.lines) ops.push(color, fill ?? 0, Float32Array.from(values, (value) => value ?? NaN));
    scheduleFlush();
  },
  selectAll(id: number) {
    ops.push(Op.SelectAll, id);
    scheduleFlush();
  },
  append(parent: number, child: number) {
    ops.push(Op.Append, parent, child);
    scheduleFlush();
    adopt(parent, child);
  },
  insert(parent: number, child: number, before: number) {
    ops.push(Op.Insert, parent, child, before);
    scheduleFlush();
    adopt(parent, child);
  },
  remove(id: number) {
    ops.push(Op.Remove, id);
    scheduleFlush();
    const parent = parents.get(id);
    if (parent !== undefined) children.get(parent)?.delete(id);
    forget(id);
  },
  holds(ancestor: number, id: number): boolean {
    let current: number | undefined = id;
    while (current !== undefined && current !== ancestor) current = parents.get(current);
    return current === ancestor;
  },
  ancestor(id: number, wanted: (id: number) => boolean): number | undefined {
    let current = parents.get(id);
    while (current !== undefined && !wanted(current)) current = parents.get(current);
    return current;
  },
  press(id: number) {
    handlers.get(id)?.get("click")?.();
  },
  focus(id: number, ring: number, color: string) {
    ops.push(Op.Focus, id, ring, color);
    scheduleFlush();
  },
  square(on: boolean) {
    ops.push(Op.Square, Number(on));
    scheduleFlush();
  },
  represent(id: number, toplevel: number) {
    ops.push(Op.Represent, id, toplevel);
    scheduleFlush();
  },
  image(id: number, source: string, fit: "cover" | "contain", tint: string, pixelated: boolean) {
    ops.push(Op.Image, id, source, fit, tint, pixelated);
    scheduleFlush();
  },
  popupTarget(id: number, name: string) {
    popupTargets.set(id, name);
  },
  onParentPress(id: number, handler: (target?: string) => void) {
    host.handle(id, "parentpress", target => handler(popupTargets.get(target)));
  },
  popup(id: number, side: string, align: string, gap: number, overlap: number, margin: number, shift: number, fromCenter: boolean, grab: boolean, parentPress: boolean, sheet: boolean, fluid?: boolean | number) {
    ops.push(Op.Popup, id, side, align, gap, overlap, margin, shift, fromCenter, grab, parentPress, sheet, fluid);
    scheduleFlush();
  },
  decoration(id: number, toplevel: number) {
    ops.push(Op.Decoration, id, toplevel);
    scheduleFlush();
  },
  cover(id: number, output: number) {
    ops.push(Op.Cover, id, output);
    scheduleFlush();
  },
  preview(id: number, toplevel: number) {
    ops.push(Op.Preview, id, toplevel);
    scheduleFlush();
  },
  sheet(id: number, toplevel: number, top: number) {
    ops.push(Op.Sheet, id, toplevel, top);
    scheduleFlush();
  },
  layer(id: number, place: LayerPlace) {
    const [top, right, bottom, left] = place.margin ?? [0, 0, 0, 0];
    const edges = (place.anchor ?? []).reduce((bits, edge) => bits | EDGE_BITS[edge], 0);
    ops.push(Op.Layer, id, place.output ?? -1, place.level ?? "top", edges, place.width, place.height, place.exclusiveZone ?? 0, top, right, bottom, left, place.input ?? true, ...(place.passive ?? [0, 0, 0, 0]), place.keyboard ?? "none", place.overLock ?? false, place.boardNote ?? 0);
    scheduleFlush();
  },
  ink(id: number, tool: InkTool, eraser: number) {
    const pen = typeof tool === "object" ? tool : null;
    const kind = pen ? "pen" : tool === "eraser" ? "eraser" : "none";
    ops.push(Op.Ink, id, kind, pen?.color ?? "", pen?.width ?? 0, pen?.opacity ?? 1, pen?.pressure ?? false, pen?.beneath ?? false, eraser);
    scheduleFlush();
  },
  showInk(id: number, strokes: number[], shown: boolean) {
    ops.push(Op.ShowInk, id, shown, strokes);
    scheduleFlush();
  },
  onInkDrawn(id: number, handler: (stroke: number, numbers: Float32Array) => void) {
    inkDrawnHandlers.set(id, handler);
  },
  onInkErased(id: number, handler: (strokes: Uint32Array) => void) {
    inkErasedHandlers.set(id, handler);
  },
  mount(id: number) {
    ops.push(Op.Mount, id);
    scheduleFlush();
  },
  on(id: number, event: Listener, handler: Handler) {
    host.listen(id, event);
    host.handle(id, event, handler);
  },
  accessibility(id: number, role: string, label: string, disabled: boolean, checked: number, hidden: boolean, focusable: boolean, value: string) {
    ops.push(Op.Accessibility, id, role, label, disabled, checked, hidden, focusable, value);
    scheduleFlush();
  },
  listen(id: number, kind: Listener) {
    let kinds = listening.get(id);
    if (!kinds) listening.set(id, (kinds = new Set()));
    if (kinds.has(kind)) return;
    kinds.add(kind);
    ops.push(Op.Listen, id, kind);
    scheduleFlush();
  },
  takeFiles(id: number, hover: (over: boolean) => void, drop: (uris: string[], x: number, y: number, internal: boolean) => void) {
    host.listen(id, "files");
    host.handle(id, "filehover", (over) => hover(over === 1));
    fileHandlers.set(id, drop);
  },
  startFileDrag(uris: string[], icon?: string) {
    if (uris.length > 0) adler.giveFiles(uris, icon);
  },
  giveFiles(id: number, give: () => { uris: string[]; icon?: string }) {
    host.listen(id, "givefiles");
    host.handle(id, "givefiles", () => {
      const { uris, icon } = give();
      host.startFileDrag(uris, icon);
    });
  },
  handle(id: number, event: string, handler: Handler) {
    let events = handlers.get(id);
    if (!events) handlers.set(id, (events = new Map()));
    events.set(event, handler);
  },
  onKey(listener: (key: Key) => boolean | void): () => void {
    keyListeners.add(listener);
    return () => keyListeners.delete(listener);
  },
  onSurfaceKey(id: number, listener: (key: Key) => void, exclusive = false) {
    surfaceKeyListeners.set(id, { listener, exclusive });
  },
  onKeyRelease(listener: (key: Key) => void): () => void {
    releaseListeners.add(listener);
    return () => releaseListeners.delete(listener);
  },
  onScroll(listener: (delta: number, sideways: number) => void): () => void {
    scrollListeners.add(listener);
    return () => scrollListeners.delete(listener);
  },
};
