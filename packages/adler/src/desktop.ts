import { notify } from "./attempt.ts";
import type { AppInfo, Output, Screen, Toplevel, ToplevelAction, Workspaces } from "./host.ts";
import type { AdlerNode } from "./jsx-runtime.ts";
import { onCleanup, batch, createSignal, createStore, type Accessor, type Setter } from "./signals.ts";

const [list, setList] = createSignal<Toplevel[]>([]);
const [starting, setStarting] = createSignal<string[]>([]);
const [screenSize, setScreenSize] = createSignal<Screen>({ width: 0, height: 0 });
const [outputList, setOutputs] = createSignal<Output[]>([]);
const [displaysAwake, setDisplaysAwake] = createSignal(true);
const [keyboardHere, setKeyboardHere] = createSignal(false);
const [inSight, setInSight] = createSignal(true);
const [appRevision, setAppRevision] = createSignal(0);
const [workspaceList, setWorkspaces] = createSignal<Workspaces>({ count: 1, active: 0 });
const pointedListeners = new Set<(workspaces: Workspaces) => void>();
const windows = new Map<number, ReturnType<typeof createStore<Toplevel>>>();
const feeds = new Map<string, [Accessor<unknown>, Setter<unknown>]>();

adler.appsChanged = () => setAppRevision((revision) => revision + 1);
adler.toplevels = (changed, order) =>
  batch(() => {
    for (const window of changed) {
      const known = windows.get(window.id);
      if (known) known[1](window);
      else windows.set(window.id, createStore(window as Toplevel));
    }
    if (!order) return;
    for (const id of windows.keys()) if (!order.includes(id)) windows.delete(id);
    setList(order.map((id) => windows.get(id)![0]));
  });
adler.launching = setStarting;
adler.screen = (width, height) =>
  setScreenSize((previous) => (previous.width === width && previous.height === height ? previous : { width, height }));
adler.outputs = setOutputs;
adler.displaysEvent = setDisplaysAwake;
adler.windowFocusEvent = setKeyboardHere;
adler.windowShownEvent = setInSight;
adler.workspacesEvent = (count, active) =>
  setWorkspaces((previous) => (previous.count === count && previous.active === active ? previous : { count, active }));
adler.workspacePointedEvent = (active, count) => notify(pointedListeners, { count, active });
adler.emit = (topic, value) => channel(topic)[1](value);

function channel(topic: string): [Accessor<unknown>, Setter<unknown>] {
  let found = feeds.get(topic);
  if (!found) feeds.set(topic, (found = createSignal<unknown>(adler.feeds[topic])));
  return found;
}

export const toplevels = list;
export const launching = starting;
export const screen = screenSize;
export const outputs = outputList;
export const displaysOn = displaysAwake;
/** Whether one of the app’s own windows is the one being typed in. */
export const windowFocused = keyboardHere;
/** Whether the window can be seen, which it can’t while it’s minimized, on another workspace or the displays are off. */
export const windowShown = inSight;
export const workspaces = workspaceList;

export function activateWorkspace(index: number): void {
  adler.workspace(index);
}

export function stepWorkspace(steps: number): void {
  adler.stepWorkspace(steps);
}

export function onWorkspacePointed(listener: (workspaces: Workspaces) => void): () => void {
  pointedListeners.add(listener);
  return () => pointedListeners.delete(listener);
}

export function feed<T>(topic: string): Accessor<T | undefined> {
  return channel(topic)[0] as Accessor<T | undefined>;
}

export function controlToplevel(id: number, action: ToplevelAction): void {
  adler.toplevel(id, action);
}

export function app(appId: string): AppInfo {
  appRevision();
  return adler.app(appId);
}

export function appRunning(program: string): string | null {
  return adler.appRunning(program);
}

export function apps(): AppInfo[] {
  appRevision();
  return adler.apps();
}

export function setAppLanguage(tag: string): void {
  adler.appLanguage(tag);
  adler.appsChanged();
}

export function symbol(name: string): string {
  return adler.symbol(name);
}

export function spawn(...command: string[]): void {
  adler.spawn(command);
}

export function run(...command: string[]): void {
  adler.run(command);
}

export function post(topic: string, value: unknown): void {
  adler.post(topic, JSON.stringify(value));
}

export interface Margin {
  top?: number;
  right?: number;
  bottom?: number;
  left?: number;
}

export function showLayer(width: number, height: number, exclusiveZone = 0, margin: Margin = {}): void {
  adler.layer(width, height, exclusiveZone, margin.top ?? 0, margin.right ?? 0, margin.bottom ?? 0, margin.left ?? 0);
}

export function hideLayer(): void {
  adler.layer(null);
}

export function windowAction(action: "move" | "minimize" | "toggle-maximize"): void {
  adler.windowAction(action);
}

let closeHandler: (() => void) | undefined;

export function onCloseRequest(handler: () => void): void {
  closeHandler = handler;
  onCleanup(() => {
    if (closeHandler === handler) closeHandler = undefined;
  });
}

export function requestClose(): void {
  (closeHandler ?? quit)();
}

adler.requestClose = requestClose;

export function quit(): void {
  adler.quit();
}

export type Cursor = "default" | "text" | "pointer" | "crosshair" | "hidden" | "move" | "n-resize" | "s-resize" | "e-resize" | "w-resize" | "ne-resize" | "nw-resize" | "se-resize" | "sw-resize";

export function cursor(shape: Cursor): void {
  adler.cursor(shape);
}

export function refreshHover(): void {
  adler.refreshHover();
}

export function copyFile(path: string, mime: string): void {
  adler.copyFile(path, mime);
}

export function forgetImage(source: string): void {
  adler.forgetImage(source);
}

export function measureToplevels(): void {
  adler.measureToplevels();
}

export function revealSession(): void {
  adler.revealSession();
}

export function focusLayer(layer: AdlerNode): void {
  adler.focusLayer(layer.id);
}

export function launch(appId: string, uris: string[] = [], action?: string): void {
  adler.launch(appId, uris, action);
}

export function open(uri: string): void {
  adler.open(uri);
}
