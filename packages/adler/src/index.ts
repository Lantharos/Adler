import { host, type Key, type Toplevel, type ToplevelAction } from "./host.ts";
import { nodes, type Child } from "./jsx-runtime.ts";
import { onCleanup, untrack } from "./signals.ts";
import type { Style } from "./style.ts";

export { batch, createEffect, createMemo, createSignal, onCleanup, untrack } from "./signals.ts";
export type { Accessor, Setter } from "./signals.ts";
export type { AdlerNode, Child, ImageProps, ViewProps } from "./jsx-runtime.ts";
export type { Style } from "./style.ts";
export type { Key, Toplevel, ToplevelAction };
export { toplevels, controlToplevel } from "./desktop.ts";

export function tw(classes: string): Style {
  throw new Error(`tw("${classes}") runs only through Adler's Tailwind plugin`);
}

export function render(app: () => Child): void {
  untrack(() => nodes(app())).forEach(host.mount);
}

export function onKey(listener: (key: Key) => void): void {
  onCleanup(host.onKey(listener));
}
