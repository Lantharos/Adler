import { host } from "../core/host.ts";
import type { Key } from "../core/native.ts";
import { places, type PlacedView } from "./places.ts";
import { tone, type Color } from "../nodes/scheme.ts";
import { createEffect, createSignal } from "../core/signals.ts";

export interface Stop {
  interactive: boolean;
  disabled: boolean;
  checked: boolean;
  typing: boolean;
  ring: boolean;
  onKey?: (key: Key) => boolean | void;
  onFocus?: (focused: boolean) => void;
}

interface Layer {
  node: number;
  modal: boolean;
  before: number | null;
}

type Reveal = (top: number, bottom: number) => void;

const PRESS = new Set(["Return", "KP_Enter", "space"]);
const ARROWS: Record<string, [number, number]> = { Left: [-1, 0], Right: [1, 0], Up: [0, -1], Down: [0, 1] };

const stops = new Map<number, Stop>();
const groups = new Map<number, number | null>();
const reveals = new Map<number, Reveal>();
const marks = new Set<number>();
const layers: Layer[] = [];
const recent: number[] = [];
let ringColor: string | null = null;
let current: number | null = null;
let shown = false;
let moving = false;

const [ring, setRing] = createSignal<Color | null>(null);
createEffect(() => {
  const color = ring();
  ringColor = color && tone(color);
  send();
});

/**
 * Chooses the color of the ring around the control that has the keyboard. Apps have one from the start; a desktop shell calls
 * this to turn on moving between controls with Tab, the arrow keys and Enter.
 */
export function keyboardFocus(color: Color): void {
  setRing(() => color);
}

export const focusEnabled = () => ringColor !== null;

export function addStop(id: number, stop: Stop) {
  stops.set(id, stop);
  host.listen(id, "place");
}

export function addGroup(id: number) {
  groups.set(id, null);
}

export function addReveal(id: number, reveal: Reveal) {
  reveals.set(id, reveal);
  host.listen(id, "place");
}

export function setMark(id: number, on: boolean) {
  if (on) marks.add(id);
  else marks.delete(id);
  if (!shown || moving) return;
  moving = true;
  void Promise.resolve().then(() => {
    moving = false;
    send();
  });
}

export function openLayer(node: number, modal: boolean) {
  layers.push({ node, modal, before: recent.findLast((id) => !host.holds(node, id)) || null });
  if (modal && current !== null && !host.holds(node, current)) set(null, shown);
}

export function moveFocus(id: number, ring: boolean) {
  if (current !== id || ring) set(id, ring);
}

export function leaveFocus(id: number) {
  if (current === id) set(null, false);
}

function send() {
  if (ringColor === null) return;
  const stop = current === null ? undefined : stops.get(current);
  const mark = shown && current !== null ? [...marks].find((mark) => host.holds(current!, mark)) : undefined;
  const ringed = mark ?? (shown && stop?.ring ? current! : 0);
  host.focus(current ?? 0, ringed, ringColor);
}

function set(next: number | null, ring: boolean) {
  const previous = current;
  current = next;
  shown = ring;
  if (previous !== next) {
    if (previous !== null) stops.get(previous)?.onFocus?.(false);
    if (current !== next) return;
    if (next !== null) stops.get(next)?.onFocus?.(true);
    recent.push(next ?? 0);
    if (recent.length > 8) recent.shift();
  }
  send();
}

export function pointed(id: number) {
  if (ringColor === null) return;
  const typing = current !== null && stops.get(current)?.typing;
  if (!typing) set(stops.get(id)?.interactive ? id : null, false);
}

export function dropStop(id: number) {
  groups.delete(id);
  reveals.delete(id);
  marks.delete(id);
  if (stops.delete(id) && current === id) current = null;
  const at = layers.findIndex((layer) => layer.node === id);
  if (at === -1) return;
  const [{ before }] = layers.splice(at, 1) as [Layer];
  const inside = layers.at(-1);
  void Promise.resolve().then(() => {
    const above = layers[at];
    if (above) {
      if (above.before === null || !stops.has(above.before)) above.before = before;
    } else if (current === null && before !== null && stops.has(before) && inside === layers.at(-1)) {
      set(before, shown);
    }
  });
}

function reachable(all: PlacedView[]): PlacedView[] {
  const modal = layers.findLast((layer) => layer.modal);
  return all.filter(({ node }) => {
    const stop = stops.get(node);
    return stop?.interactive && !stop.disabled && (!modal || host.holds(modal.node, node));
  });
}

function groupOf(node: number, root: number): number | undefined {
  return host.ancestor(node, (id) => groups.has(id)) ?? (popups(root) ? root : undefined);
}

const popups = (root: number) => layers.some((layer) => !layer.modal && layer.node === root);

function representative(group: number, members: PlacedView[]): PlacedView {
  const last = groups.get(group);
  return (
    members.find(({ node }) => stops.get(node)!.checked) ?? members.find(({ node }) => node === last) ?? members[0]!
  );
}

function tabOrder(views: PlacedView[], root: number): PlacedView[] {
  const grouped = Map.groupBy(views, ({ node }) => groupOf(node, root));
  const seen = new Set<number>();
  return views.flatMap((view) => {
    const group = groupOf(view.node, root);
    if (group === undefined) return [view];
    if (seen.has(group)) return [];
    seen.add(group);
    const members = grouped.get(group)!;
    return [members.find(({ node }) => node === current) ?? representative(group, members)];
  });
}

function toward(views: PlacedView[], from: PlacedView, [dx, dy]: [number, number]): PlacedView | undefined {
  const x = from.x + from.width / 2;
  const y = from.y + from.height / 2;
  let best: PlacedView | undefined;
  let shortest = Infinity;
  for (const view of views) {
    const across = view.x + view.width / 2 - x;
    const down = view.y + view.height / 2 - y;
    const ahead = across * dx + down * dy;
    if (view === from || ahead < 1) continue;
    const distance = ahead + 3 * Math.abs(across * dy + down * dx);
    if (distance < shortest) [best, shortest] = [view, distance];
  }
  return best;
}

function go(view: PlacedView | undefined, all: PlacedView[]) {
  if (!view) return;
  const group = host.ancestor(view.node, (id) => groups.has(id));
  if (group !== undefined) groups.set(group, view.node);
  set(view.node, true);
  for (const port of all) {
    if (host.holds(port.node, view.node)) reveals.get(port.node)?.(view.y - port.y, view.y + view.height - port.y);
  }
}

/** Keys the focused control takes before the app sees them. */
export function focusedKey(key: Key, root: number): boolean {
  if (ringColor === null || !key.pressed) return false;
  const stop = current === null ? undefined : stops.get(current);
  if (stop?.onKey?.(key)) return true;
  if (stop?.typing || key.ctrl || key.alt || key.logo) return false;
  if (PRESS.has(key.key)) {
    if (!stop || !shown || stop.disabled) return false;
    if (!key.repeat) host.press(current!);
    return true;
  }
  const direction = ARROWS[key.key];
  if (!direction && key.key !== "Home" && key.key !== "End") return false;
  const popup = popups(root);
  if (!popup && !shown) return false;
  const group = current === null ? (popup ? root : undefined) : groupOf(current, root);
  if (group === undefined) return false;
  const all = places();
  const members = reachable(all).filter(({ node }) => groupOf(node, root) === group);
  const from = members.find(({ node }) => node === current);
  if (!direction) go(key.key === "Home" ? members[0] : members.at(-1), all);
  else if (from) go(toward(members, from, direction), all);
  else go(direction[0] + direction[1] > 0 ? members[0] : members.at(-1), all);
  return true;
}

/** Tab, once nothing in the app has taken it. */
export function tabKey(key: Key, root: number) {
  const back = key.key === "ISO_Left_Tab" || (key.key === "Tab" && key.shift);
  if (ringColor === null || (!back && key.key !== "Tab") || key.ctrl || key.alt || key.logo) return;
  const all = places();
  const order = tabOrder(reachable(all), root);
  const at = order.findIndex(({ node }) => node === current);
  const next = at === -1 ? (back ? order.length - 1 : 0) : (at + (back ? -1 : 1) + order.length) % order.length;
  go(order[next], all);
}
