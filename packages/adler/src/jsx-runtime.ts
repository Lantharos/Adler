import { host } from "./host.ts";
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
  children?: Child;
}

export interface ImageProps {
  class?: string;
  style?: Style | (() => Style);
  src: string | (() => string);
  fit?: "cover" | "contain";
  onClick?: () => void;
}

type Component<P> = (props: P) => Child;

export declare namespace JSX {
  type Element = Child;
  interface IntrinsicElements {
    view: ViewProps;
    image: ImageProps;
  }
  interface ElementChildrenAttribute {
    children: {};
  }
}

export function jsx<P>(type: "view" | "image" | Component<P>, props: P): Child {
  if (typeof type === "function") return untrack(() => type(props));
  if (type === "image") return image(props as ImageProps);
  return view(props as ViewProps);
}

export { jsx as jsxs, jsx as jsxDEV };

export function Fragment(props: { children?: Child }): Child {
  return props.children;
}

function view(props: ViewProps): AdlerNode {
  const id = host.create();
  const { style, onClick, children } = props;
  if (typeof style === "function") createEffect(() => host.style(id, style()));
  else if (style) host.style(id, style);
  if (onClick) host.on(id, "click", onClick);
  if (isText(children)) host.text(id, String(children));
  else if (typeof children === "function") region(id, children);
  else nodes(children).forEach((child) => host.append(id, child));
  return { id };
}

function image(props: ImageProps): AdlerNode {
  const id = host.create();
  const { style, src, fit = "cover", onClick } = props;
  if (typeof style === "function") createEffect(() => host.style(id, style()));
  else if (style) host.style(id, style);
  if (typeof src === "function") createEffect(() => host.image(id, src(), fit));
  else host.image(id, src, fit);
  if (onClick) host.on(id, "click", onClick);
  return { id };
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
    current.forEach(host.remove);
    current = nodes(value);
    textNode = isText(value) ? current[0]! : null;
    current.forEach((child) => host.insert(parent, child, end));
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
