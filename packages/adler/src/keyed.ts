import type { AdlerNode, Child } from "./jsx-runtime.ts";
import { nodes } from "./jsx-runtime.ts";
import { createRoot, createSignal, onCleanup, untrack, type Setter } from "./signals.ts";

interface Item<T> {
  nodes: AdlerNode[];
  set: Setter<T>;
  dispose: () => void;
}

export interface ForProps<T, K> {
  each: () => readonly T[];
  by: (item: T) => K;
  children: (item: () => T) => Child;
}

export function For<T, K>(props: ForProps<T, K>): Child {
  let items = new Map<K, Item<T>>();
  onCleanup(() => items.forEach((item) => item.dispose()));
  return () => {
    const next = new Map<K, Item<T>>();
    for (const value of props.each()) {
      const key = props.by(value);
      if (next.has(key)) continue;
      const known = items.get(key);
      if (known) {
        known.set(() => value);
        next.set(key, known);
        continue;
      }
      next.set(
        key,
        createRoot((dispose) => {
          const [read, set] = createSignal(value);
          const made = untrack(() => nodes(props.children(read))).map((id) => ({ id }));
          return { nodes: made, set, dispose };
        }),
      );
    }
    items.forEach((item, key) => {
      if (!next.has(key)) item.dispose();
    });
    items = next;
    return [...next.values()].flatMap((item) => item.nodes);
  };
}
