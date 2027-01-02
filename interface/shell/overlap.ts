import { createEffect, createSignal, onCleanup, type Accessor } from "../core/signals.ts";

export interface Area {
  x: number;
  y: number;
  width: number;
  height: number;
}

const listeners = new Map<number, (windows: Area[]) => void>();
let nextId = 1;

adler.overlapEvent = (id, windows) =>
  listeners.get(id)?.(windows.map(([x, y, width, height]) => ({ x, y, width, height })));

export function windowsOver(output: () => number, area: () => Area | null): Accessor<Area[]> {
  const id = nextId++;
  const [windows, setWindows] = createSignal<Area[]>([]);
  listeners.set(id, setWindows);
  createEffect(() => {
    const watched = area();
    if (watched) adler.overlap(id, output(), watched.x, watched.y, watched.width, watched.height);
    else {
      adler.unwatchOverlap(id);
      setWindows((previous) => (previous.length === 0 ? previous : []));
    }
  });
  onCleanup(() => {
    listeners.delete(id);
    adler.unwatchOverlap(id);
  });
  return windows;
}

export function peek(on: boolean | "hide"): void {
  adler.peek(on === "hide" ? 2 : Number(on));
}
