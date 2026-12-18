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
}

export interface InkPen {
  color: string;
  width: number;
  opacity?: number;
  pressure?: boolean;
  beneath?: boolean;
}

export type InkTool = InkPen | "eraser" | null;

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
  margin?: [number, number, number, number];
  input?: boolean;
  keyboard?: "none" | "onDemand" | "exclusive";
}

export interface Key {
  key: string;
  text: string | null;
  shift: boolean;
  ctrl: boolean;
  alt: boolean;
  logo: boolean;
  pressed: boolean;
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
  colorMode: string;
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

export type ToplevelAction = "move" | "resize" | "float" | "park" | `${"tile" | "snap"}:${number},${number},${number},${number}` | "activate" | "minimize" | "maximize" | "alwaysOnTop" | "notAlwaysOnTop" | "close" | "wait" | "forceQuit" | "sticky" | "notSticky" | `workspace:${number}` | `display:${Direction}`;

interface Native {
  flush(ops: unknown[]): void;
  log(message: string): void;
  toplevel(id: number, action: ToplevelAction): void;
  app(appId: string): AppInfo;
  appRunning(program: string): string | null;
  apps(): AppInfo[];
  appLanguage(tag: string): void;
  symbol(name: string): string;
  quit(): void;
  spawn(command: string[]): void;
  post(topic: string, json: string): void;
  layer(width: number | null, height?: number, exclusiveZone?: number, top?: number, right?: number, bottom?: number, left?: number): void;
  launch(appId: string, uris: string[], action?: string): void;
  open(uri: string): void;
  giveFiles(uris: string[], icon?: string): void;
  copyFile(path: string, mime: string): void;
  forgetImage(source: string): void;
  revealSession(): void;
  focusLayer(id: number): void;
  cursor(shape: string): void;
  measureToplevels(): void;
  activateInputSource(index: number): void;
  activateInputProperty(key: string, checked: boolean): void;
  timer(milliseconds: number): number;
  cancelTimer(id: number): void;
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
  measureText(text: string, style: Style): Measured;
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
    feeds: Record<string, unknown>;
    dispatch(node: number, event: string, ...args: number[]): void;
    files(node: number, uris: string[], x: number, y: number): void;
    key(key: Key & { root: number }): void;
    scroll(delta: number): void;
    toplevels(toplevels: Toplevel[]): void;
    launching(appIds: string[]): void;
    screen(width: number, height: number): void;
    outputs(outputs: Output[]): void;
    emit(topic: string, value: unknown): void;
    fire(timers: number[]): void;
    shortcutEvent(id: number, phase: "pressed" | "released" | "cancelled", output: string | undefined, serial: number): void;
    lockKeys(capsLock: boolean, numLock: boolean): void;
    displaysEvent(on: boolean): void;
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
export type Listener = "click" | "middleclick" | "drag" | "scroll" | "menu" | "move" | "hover" | "files" | "givefiles" | "layout";

const handlers = new Map<number, Map<string, Handler>>();
const fileHandlers = new Map<number, (uris: string[], x: number, y: number) => void>();
const listening = new Map<number, Set<Listener>>();
const children = new Map<number, number[]>();
const parents = new Map<number, number>();
const keyListeners = new Set<(key: Key) => void>();
const releaseListeners = new Set<(key: Key) => void>();
const surfaceKeyListeners = new Map<number, (key: Key) => void>();
const scrollListeners = new Set<(delta: number) => void>();

globalThis.console = { log: (...parts: unknown[]) => adler.log(parts.map(String).join(" ")) } as Console;
adler.dispatch = (node, event, ...args) => handlers.get(node)?.get(event)?.(...args);
adler.files = (node, uris, x, y) => fileHandlers.get(node)?.(uris, x, y);
adler.key = ({ root, ...key }) => {
  const listening = key.pressed ? keyListeners : releaseListeners;
  for (const listener of [...listening]) if (listening.has(listener)) listener(key);
  if (key.pressed) surfaceKeyListeners.get(root)?.(key);
};
adler.scroll = (delta) => scrollListeners.forEach((listener) => listener(delta));

function push(...op: unknown[]) {
  ops.push(...op);
  if (!scheduled) {
    scheduled = true;
    Promise.resolve().then(flush);
  }
}

function adopt(parent: number, child: number, place: (siblings: number[]) => void) {
  let siblings = children.get(parent);
  if (!siblings) children.set(parent, (siblings = []));
  place(siblings);
  parents.set(child, parent);
}

function forget(id: number) {
  children.get(id)?.forEach(forget);
  children.delete(id);
  parents.delete(id);
  handlers.delete(id);
  surfaceKeyListeners.delete(id);
  fileHandlers.delete(id);
  listening.delete(id);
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
    push(Op.Create, id);
    return id;
  },
  style(id: number, style: Style) {
    push(Op.Style, id, style);
  },
  text(id: number, content: string) {
    push(Op.Text, id, content);
  },
  append(parent: number, child: number) {
    push(Op.Append, parent, child);
    adopt(parent, child, (siblings) => siblings.push(child));
  },
  insert(parent: number, child: number, before: number) {
    push(Op.Insert, parent, child, before);
    adopt(parent, child, (siblings) => siblings.splice(siblings.indexOf(before), 0, child));
  },
  remove(id: number) {
    push(Op.Remove, id);
    const parent = parents.get(id);
    if (parent !== undefined) {
      const siblings = children.get(parent)!;
      siblings.splice(siblings.indexOf(id), 1);
    }
    forget(id);
  },
  represent(id: number, toplevel: number) {
    push(Op.Represent, id, toplevel);
  },
  image(id: number, source: string, fit: "cover" | "contain", tint: string) {
    push(Op.Image, id, source, fit, tint);
  },
  popup(id: number, side: string, align: string, gap: number, overlap: number, shift: number, fromCenter: boolean, grab: boolean, fluid?: boolean | number) {
    push(Op.Popup, id, side, align, gap, overlap, shift, fromCenter, grab, fluid);
  },
  decoration(id: number, toplevel: number) {
    push(Op.Decoration, id, toplevel);
  },
  cover(id: number, output: number) {
    push(Op.Cover, id, output);
  },
  preview(id: number, toplevel: number) {
    push(Op.Preview, id, toplevel);
  },
  sheet(id: number, toplevel: number, top: number) {
    push(Op.Sheet, id, toplevel, top);
  },
  layer(id: number, place: LayerPlace) {
    const [top, right, bottom, left] = place.margin ?? [0, 0, 0, 0];
    const edges = (place.anchor ?? []).reduce((bits, edge) => bits | EDGE_BITS[edge], 0);
    push(Op.Layer, id, place.output ?? -1, place.level ?? "top", edges, place.width, place.height, place.exclusiveZone ?? 0, top, right, bottom, left, place.input ?? true, place.keyboard ?? "none", place.overLock ?? false);
  },
  ink(id: number, tool: InkTool, eraser: number) {
    const pen = typeof tool === "object" ? tool : null;
    const kind = pen ? "pen" : tool === "eraser" ? "eraser" : "none";
    push(Op.Ink, id, kind, pen?.color ?? "", pen?.width ?? 0, pen?.opacity ?? 1, pen?.pressure ?? false, pen?.beneath ?? false, eraser);
  },
  showInk(id: number, strokes: number[], shown: boolean) {
    push(Op.ShowInk, id, shown, strokes);
  },
  mount(id: number) {
    push(Op.Mount, id);
  },
  on(id: number, event: Listener, handler: Handler) {
    host.listen(id, event);
    host.handle(id, event, handler);
  },
  listen(id: number, kind: Listener) {
    let kinds = listening.get(id);
    if (!kinds) listening.set(id, (kinds = new Set()));
    if (kinds.has(kind)) return;
    kinds.add(kind);
    push(Op.Listen, id, kind);
  },
  takeFiles(id: number, hover: (over: boolean) => void, drop: (uris: string[], x: number, y: number) => void) {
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
  onKey(listener: (key: Key) => void): () => void {
    keyListeners.add(listener);
    return () => keyListeners.delete(listener);
  },
  onSurfaceKey(id: number, listener: (key: Key) => void) {
    surfaceKeyListeners.set(id, listener);
  },
  onKeyRelease(listener: (key: Key) => void): () => void {
    releaseListeners.add(listener);
    return () => releaseListeners.delete(listener);
  },
  onScroll(listener: (delta: number) => void): () => void {
    scrollListeners.add(listener);
    return () => scrollListeners.delete(listener);
  },
};
