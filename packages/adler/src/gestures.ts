import { createSignal, onCleanup } from "./signals.ts";

type Swipe = (phase: "begin" | "update" | "end" | "cancel", progress: number, velocity: number) => void;
const handlers = new Map<number, Swipe>();
let nextId = 1;

const [motion, setMotion] = createSignal<"full" | "reduced" | "off">("full");
export { motion };

adler.motionEvent = setMotion;
adler.swipeEvent = (id, phase, progress, velocity) => handlers.get(id)?.(phase, progress, velocity);

export function onSwipe(fingers: number, axis: "vertical" | "horizontal", handler: Swipe): void {
  const id = nextId++;
  handlers.set(id, handler);
  adler.swipe(id, fingers, axis === "vertical");
  onCleanup(() => {
    handlers.delete(id);
    adler.releaseSwipe(id);
  });
}

export function slideWorkspaces(position: number): void {
  adler.slideWorkspaces(position);
}

export function settleWorkspaces(index: number, velocity: number): void {
  adler.settleWorkspaces(index, velocity);
}
