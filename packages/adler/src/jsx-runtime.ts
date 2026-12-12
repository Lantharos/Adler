import { host } from "./host.ts";
import { resolve, tone, toned, type Color } from "./scheme.ts";
import { createEffect, untrack } from "./signals.ts";
import type { Style } from "./style.ts";

export interface AdlerNode {
  readonly id: number;
}

export type Child = AdlerNode | string | number | boolean | null | undefined | (() => Child) | Child[];

export interface ViewProps {
  class?: string;
  style?: Style | (() => Style);
  onClick?: () => void;
  represents?: number[];
  children?: Child;
}

export interface ImageProps {
  class?: string;
  style?: Style | (() => Style);
  src: string | (() => string);
  fit?: "cover" | "contain";
  tint?: Color;
  onClick?: () => void;
}

export interface PopupProps {
  class?: string;
  style?: Style | (() => Style);
  side?: "top" | "bottom" | "left" | "right";
  align?: "start" | "center" | "end";
  gap?: number;
  fromCenter?: boolean;
  onClose?: () => void;
  children?: Child;
}

export interface DecorationProps {
  class?: string;
  style?: Style | (() => Style);
  toplevel: number;
  onMenu?: (x: number, y: number) => void;
  children?: Child;
}

type Component<P> = (props: P) => Child;

export declare namespace JSX {
  type Element = Child;
  interface IntrinsicElements {
    view: ViewProps;
    image: ImageProps;
    popup: PopupProps;
    decoration: DecorationProps;
  }
  interface ElementChildrenAttribute {
    children: {};
  }
}

export function jsx<P>(type: "view" | "image" | "popup" | "decoration" | Component<P>, props: P): Child {
  if (typeof type === "function") return untrack(() => type(props));
  if (type === "image") return image(props as ImageProps);
  if (type === "popup") return popup(props as PopupProps);
  if (type === "decoration") return decoration(props as DecorationProps);
  return view(props as ViewProps);
}

export { jsx as jsxs, jsx as jsxDEV };

export function Fragment(props: { children?: Child }): Child {
  return props.children;
}

function applyStyle(id: number, style: Style | (() => Style) | undefined) {
  if (typeof style === "function") createEffect(() => host.style(id, resolve(style())));
  else if (style && toned(style)) createEffect(() => host.style(id, resolve(style)));
  else if (style) host.style(id, style);
}

function view(props: ViewProps): AdlerNode {
  const id = host.create();
  const { style, onClick, represents, children } = props;
  applyStyle(id, style);
  if (onClick) host.on(id, "click", onClick);
  represents?.forEach((toplevel) => host.represent(id, toplevel));
  if (isText(children)) host.text(id, String(children));
  else adopt(id, children);
  return { id };
}

function popup(props: PopupProps): AdlerNode {
  const id = host.create();
  const { style, side = "bottom", align = "center", gap = 0, fromCenter = false, onClose, children } = props;
  host.popup(id, side, align, gap, fromCenter);
  applyStyle(id, style);
  if (onClose) host.on(id, "close", onClose);
  adopt(id, children);
  return { id };
}

function decoration(props: DecorationProps): AdlerNode {
  const id = host.create();
  const { style, toplevel, onMenu, children } = props;
  host.decoration(id, toplevel);
  applyStyle(id, style);
  if (onMenu) host.handle(id, "menu", onMenu);
  adopt(id, children);
  return { id };
}

function image(props: ImageProps): AdlerNode {
  const id = host.create();
  const { style, src, fit = "cover", tint = "", onClick } = props;
  applyStyle(id, style);
  if (typeof src === "function" || typeof tint === "object") {
    createEffect(() => host.image(id, typeof src === "function" ? src() : src, fit, tone(tint)));
  } else {
    host.image(id, src, fit, tint);
  }
  if (onClick) host.on(id, "click", onClick);
  return { id };
}

function adopt(parent: number, child: Child) {
  if (typeof child === "function") region(parent, child);
  else if (Array.isArray(child)) child.forEach((part) => adopt(parent, part));
  else nodes(child).forEach((node) => host.append(parent, node));
}

function region(parent: number, read: () => Child) {
  const end = host.create();
  host.style(end, { display: "none" });
  host.append(parent, end);
  let current: number[] = [];
  let textNode: number | null = null;
  createEffect(() => {
    const value = read();
    if (isText(value) && textNode !== null) {
      host.text(textNode, String(value));
      return;
    }
    const next = nodes(value);
    const kept = new Set(next.filter((child) => current.includes(child)));
    current.filter((child) => !kept.has(child)).forEach(host.remove);
    next.forEach((child, index) => {
      if (kept.has(child)) return;
      const before = next.slice(index + 1).find((later) => kept.has(later)) ?? end;
      host.insert(parent, child, before);
    });
    current = next;
    textNode = isText(value) ? current[0]! : null;
  });
}

export function nodes(child: Child): number[] {
  if (child === null || child === undefined || typeof child === "boolean") return [];
  if (Array.isArray(child)) return child.flatMap(nodes);
  if (typeof child === "function") return nodes(child());
  if (isText(child)) {
    const id = host.create();
    host.text(id, String(child));
    return [id];
  }
  return [child.id];
}

function isText(child: Child): child is string | number {
  return typeof child === "string" || typeof child === "number";
}
