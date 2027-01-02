import { notify } from "../core/attempt.ts";
import type { Workspaces } from "../core/native.ts";
import { createSignal, onCleanup } from "../core/signals.ts";

type Swipe = (phase: "begin" | "update" | "end" | "cancel", progress: number, velocity: number) => void;
const handlers = new Map<number, Swipe>();
let nextId = 1;

const [workspaceList, setWorkspaces] = createSignal<Workspaces>({ count: 1, active: 0 });
const pointedListeners = new Set<(workspaces: Workspaces) => void>();

adler.workspacesEvent = (count, active) =>
  setWorkspaces((previous) => (previous.count === count && previous.active === active ? previous : { count, active }));
adler.workspacePointedEvent = (active, count) => notify(pointedListeners, { count, active });
adler.swipeEvent = (id, phase, progress, velocity) => handlers.get(id)?.(phase, progress, velocity);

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
