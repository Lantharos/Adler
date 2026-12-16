import type { AppInfo, Output, Screen, Toplevel, ToplevelAction } from "./host.ts";
import type { AdlerNode } from "./jsx-runtime.ts";
import { createSignal, type Accessor, type Setter } from "./signals.ts";

const [list, setList] = createSignal<Toplevel[]>([]);
const [starting, setStarting] = createSignal<string[]>([]);
const [screenSize, setScreenSize] = createSignal<Screen>({ width: 0, height: 0 });
const [outputList, setOutputs] = createSignal<Output[]>([]);
const [displaysAwake, setDisplaysAwake] = createSignal(true);
const [appLanguage, setAppLanguageSignal] = createSignal("");
const feeds = new Map<string, [Accessor<unknown>, Setter<unknown>]>();

adler.toplevels = setList;
adler.launching = setStarting;
adler.screen = (width, height) => setScreenSize({ width, height });
adler.outputs = setOutputs;
adler.displaysEvent = setDisplaysAwake;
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

export function feed<T>(topic: string): Accessor<T | undefined> {
  return channel(topic)[0] as Accessor<T | undefined>;
}

export function controlToplevel(id: number, action: ToplevelAction): void {
  adler.toplevel(id, action);
}

export function app(appId: string): AppInfo {
  appLanguage();
  return adler.app(appId);
}

export function appRunning(program: string): string | null {
  return adler.appRunning(program);
}

export function apps(): AppInfo[] {
  appLanguage();
  return adler.apps();
}

export function setAppLanguage(tag: string): void {
  adler.appLanguage(tag);
  setAppLanguageSignal(tag);
}

export function symbol(name: string): string {
  return adler.symbol(name);
}

export function spawn(...command: string[]): void {
  adler.spawn(command);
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

export function quit(): void {
  adler.quit();
}

export type Cursor = "default" | "crosshair" | "hidden" | "move" | "n-resize" | "s-resize" | "e-resize" | "w-resize" | "ne-resize" | "nw-resize" | "se-resize" | "sw-resize";

export function cursor(shape: Cursor): void {
  adler.cursor(shape);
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

export function launch(appId: string, uris: string[] = []): void {
  adler.launch(appId, uris);
}
