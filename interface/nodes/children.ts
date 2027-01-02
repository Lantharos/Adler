import { host } from "../core/host.ts";
import type { Child } from "./props.ts";
import { createEffect, createSignal, type Accessor } from "../core/signals.ts";

export function adopt(parent: number, child: Child) {
  if (typeof child === "function") region(parent, child);
  else if (Array.isArray(child)) child.forEach((part) => adopt(parent, part));
  else nodes(child).forEach((node) => host.append(parent, node));
}

/** What a child holds in order: nodes, and the reactive pieces that each follow what they read on their own. */
type Part = number | Accessor<Part[]>;

function parts(child: Child): Part[] {
  if (Array.isArray(child)) return child.flatMap(parts);
  if (typeof child === "function") return [piece(child)];
  return nodes(child);
}

function piece(read: () => Child): Accessor<Part[]> {
  const [held, hold] = createSignal<Part[]>([]);
  let text: number | null = null;
  createEffect(() => {
    const value = read();
    if (isText(value) && text !== null) {
      host.text(text, String(value));
      return;
    }
    const next = parts(value);
    text = isText(value) ? (next[0] as number) : null;
    hold(next);
  });
  return held;
}

function flatten(list: Part[]): number[] {
  return list.flatMap((part) => (typeof part === "function" ? flatten(part()) : part));
}

/** A child made once and placed as often as needed: its nodes, and the pieces that go on following what they read. */
export function made(child: Child): Child[] {
  return parts(child).map((part) =>
    typeof part === "function" ? () => flatten(part()).map((id) => ({ id })) : { id: part },
  );
}

function region(parent: number, read: () => Child) {
  const end = host.create();
  host.style(end, { display: "none" });
  host.append(parent, end);
  let current: number[] = [];
  let textNode: number | null = null;
  const show = (next: number[]) => {
    const nextSet = new Set(next);
    const keptOrder: number[] = [];
    for (const child of current) {
      if (nextSet.has(child)) keptOrder.push(child);
      else host.remove(child);
    }
    let anchor = end;
    let keptCursor = keptOrder.length - 1;
    for (let index = next.length - 1; index >= 0; index--) {
      const child = next[index]!;
      if (keptCursor >= 0 && keptOrder[keptCursor] === child) {
        keptCursor--;
      } else {
        host.insert(parent, child, anchor);
      }
      anchor = child;
    }
    current = next;
  };
  createEffect(() => {
    const value = read();
    if (isText(value) && textNode !== null) {
      host.text(textNode, String(value));
      return;
    }
    const list = parts(value);
    if (list.every((part) => typeof part === "number")) show(list);
    else createEffect(() => show(flatten(list)));
    textNode = isText(value) ? current[0]! : null;
  });
}

export function nodes(child: Child): number[] {
  if (child === null || child === undefined || child === "" || typeof child === "boolean") return [];
  if (Array.isArray(child)) return child.flatMap(nodes);
  if (typeof child === "function") return nodes(child());
  if (isText(child)) {
    const id = host.create();
    host.text(id, String(child));
    return [id];
  }
  return [child.id];
}

export function isText(child: Child): child is string | number {
  return (typeof child === "string" && child !== "") || typeof child === "number";
}
