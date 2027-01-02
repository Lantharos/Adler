import type { Toplevel, ToplevelAction } from "../core/native.ts";
import { batch, createSignal, createStore } from "../core/signals.ts";

const [list, setList] = createSignal<Toplevel[]>([]);
const [starting, setStarting] = createSignal<string[]>([]);
const windows = new Map<number, ReturnType<typeof createStore<Toplevel>>>();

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

export const toplevels = list;
export const launching = starting;

export function controlToplevel(id: number, action: ToplevelAction): void {
  adler.toplevel(id, action);
}

export function measureToplevels(): void {
  adler.measureToplevels();
}
