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
  categories: string[];
  actions: AppAction[];
  icon: string;
  file: string;
  launchable: boolean;
  opensFiles: boolean;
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
}

export type ToplevelAction = "activate" | "minimize" | "maximize" | "alwaysOnTop" | "notAlwaysOnTop" | "close";

interface Native {
  flush(ops: unknown[]): void;
  log(message: string): void;
  toplevel(id: number, action: ToplevelAction): void;
  app(appId: string): AppInfo;
  apps(): AppInfo[];
  symbol(name: string): string;
  quit(): void;
  spawn(command: string[]): void;
  post(topic: string, json: string): void;
  layer(width: number | null, height?: number, exclusiveZone?: number, top?: number, right?: number, bottom?: number, left?: number): void;
  launch(appId: string, uris: string[], action?: string): void;
  open(uri: string): void;
  giveFiles(uris: string[], icon?: string): void;
  revealSession(): void;
  crosshair(shown: boolean): void;
  activateInputSource(index: number): void;
  activateInputProperty(key: string, checked: boolean): void;
  timer(milliseconds: number): number;
  cancelTimer(id: number): void;
  shortcut(id: number, accelerator: string, unmaskable: boolean, lockScreen: boolean, repeats: boolean): void;
  idle(id: number, milliseconds: number): void;
  unwatchIdle(id: number): void;
  unbindShortcut(id: number): void;
}

declare global {
  var adler: Native & {
    dispatch(node: number, event: string, ...args: number[]): void;
    files(node: number, uris: string[]): void;
    key(key: Key): void;
    scroll(delta: number): void;
    toplevels(toplevels: Toplevel[]): void;
    launching(appIds: string[]): void;
    screen(width: number, height: number): void;
    outputs(outputs: Output[]): void;
    emit(topic: string, value: unknown): void;
    fire(timers: number[]): void;
    shortcutEvent(id: number, phase: string, output?: string): void;
    lockKeys(capsLock: boolean, numLock: boolean): void;
    idleEvent(id: number, idled: boolean): void;
    inputSourcesEvent(sources: InputSource[], current: number, properties: ListedProperty[]): void;
    modifiersEvent(shift: boolean, ctrl: boolean, alt: boolean, logo: boolean): void;
  };
}

let ops: unknown[] = [];
let scheduled = false;
let nextId = 1;
type Handler = (...args: number[]) => void;
export type Listener = "click" | "drag" | "scroll" | "menu" | "move" | "hover" | "files" | "givefiles" | "layout";

const handlers = new Map<number, Map<string, Handler>>();
const fileHandlers = new Map<number, (uris: string[]) => void>();
const listening = new Map<number, Set<Listener>>();
const children = new Map<number, number[]>();
const parents = new Map<number, number>();
const keyListeners = new Set<(key: Key) => void>();
const releaseListeners = new Set<(key: Key) => void>();
const scrollListeners = new Set<(delta: number) => void>();

globalThis.console = { log: (...parts: unknown[]) => adler.log(parts.map(String).join(" ")) } as Console;
adler.dispatch = (node, event, ...args) => handlers.get(node)?.get(event)?.(...args);
adler.files = (node, uris) => fileHandlers.get(node)?.(uris);
adler.key = (key) => (key.pressed ? keyListeners : releaseListeners).forEach((listener) => listener(key));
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
  popup(id: number, side: string, align: string, gap: number, fromCenter: boolean, grab: boolean) {
    push(Op.Popup, id, side, align, gap, fromCenter, grab);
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
  takeFiles(id: number, hover: (over: boolean) => void, drop: (uris: string[]) => void) {
    host.listen(id, "files");
    host.handle(id, "filehover", (over) => hover(over === 1));
    fileHandlers.set(id, drop);
  },
  giveFiles(id: number, give: () => { uris: string[]; icon?: string }) {
    host.listen(id, "givefiles");
    host.handle(id, "givefiles", () => {
      const { uris, icon } = give();
      if (uris.length > 0) adler.giveFiles(uris, icon);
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
  onKeyRelease(listener: (key: Key) => void): () => void {
    releaseListeners.add(listener);
    return () => releaseListeners.delete(listener);
  },
  onScroll(listener: (delta: number) => void): () => void {
    scrollListeners.add(listener);
    return () => scrollListeners.delete(listener);
  },
};
