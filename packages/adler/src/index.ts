import { host, type Key } from "./host.ts";
import { nodes, type Child } from "./jsx-runtime.ts";
import { onCleanup, untrack } from "./signals.ts";

export { batch, createEffect, createMemo, createSignal, onCleanup, untrack } from "./signals.ts";
export type { Accessor, Setter } from "./signals.ts";
export type { AdlerNode, Child, ViewProps } from "./jsx-runtime.ts";
export type { Style } from "./style.ts";
export type { Key };

export function render(app: () => Child): void {
  untrack(() => nodes(app())).forEach(host.mount);
}

export function onKey(listener: (key: Key) => void): void {
  onCleanup(host.onKey(listener));
}
