import { untrack } from "../core/signals.ts";
import { graph, grid, image, ink, screen, type GraphProps, type GridProps, type ImageProps, type InkProps, type ScreenProps } from "./drawings.ts";
import { textEditor, type TextEditorProps } from "../edit/textEditor.ts";
import { popup, type PopupProps } from "./popup.ts";
import type { AdlerNode, Child, ViewProps } from "./props.ts";
import { view } from "./view.ts";

type Component<P> = (props: P) => Child;

export declare namespace JSX {
  type Element = Child;
  interface IntrinsicElements {
    view: ViewProps;
    image: ImageProps;
    popup: PopupProps;
    ink: InkProps;
    grid: GridProps;
    graph: GraphProps;
    screen: ScreenProps;
    textEditor: TextEditorProps;
  }
  interface ElementChildrenAttribute {
    children: {};
  }
}

/** What makes the node of each built-in element. */
export const elements: Record<string, (props: any) => AdlerNode> = { view, image, popup, ink, grid, graph, screen, textEditor };

export function jsx<P>(type: keyof JSX.IntrinsicElements | Component<P>, props: P): Child {
  return typeof type === "function" ? untrack(() => type(props)) : elements[type]!(props);
}

export { jsx as jsxs, jsx as jsxDEV };

export function Fragment(props: { children?: Child }): Child {
  return props.children;
}
