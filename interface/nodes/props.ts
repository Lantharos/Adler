import type { Key, Span } from "../core/native.ts";
import type { Color } from "./scheme.ts";
import type { Style } from "./style.ts";

export interface AdlerNode {
  readonly id: number;
}

export type Child = AdlerNode | string | number | boolean | null | undefined | (() => Child) | Child[];

export interface Drag {
  start?(x: number, y: number, width: number, height: number): void;
  move?(dx: number, dy: number): void;
  end?(velocityX: number, velocityY: number): void;
  cancel?(): void;
}

export interface Files {
  hover?(over: boolean): void;
  drop(uris: string[], x: number, y: number, internal: boolean): void;
}

export interface GivenFiles {
  uris: string[];
  icon?: string;
}

export interface Accessibility {
  role?: "button" | "checkbox" | "switch" | "heading" | "image" | "link" | "list" | "listitem" | "menuitem" | "slider" | "group" | "label" | "textbox" | "radio" | "dialog" | "menu" | "progress";
  label?: string;
  /** What a slider, field or progress bar shows. */
  value?: string;
  checked?: boolean;
  disabled?: boolean;
  hidden?: boolean;
}

export interface AccessibleProps {
  accessibility?: Accessibility | (() => Accessibility);
}

export interface PointerInput {
  action: "move" | "press" | "release" | "cancel";
  /** The one pressed or let go of. */
  button?: "left" | "middle" | "right";
  x: number;
  y: number;
}

export interface ViewProps extends AccessibleProps {
  popupTarget?: string;
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  /** The span is the one of `spans` that was clicked. */
  onClick?: (span?: number) => void;
  onMiddleClick?: () => void;
  onDrag?: Drag;
  smoothScroll?: boolean;
  /** Only takes scrolling that goes sideways, and leaves the rest to the view around it. */
  sideways?: boolean;
  /** `notches` says how far a mouse wheel turned, and is 0 on a touchpad. */
  onScroll?: (delta: number, sideways: number, notches: number) => void;
  onMenu?: (x: number, y: number) => void;
  onMove?: (x: number, y: number) => void;
  /** Takes the mouse with all its buttons for itself, also outside this view while one is held. */
  onPointer?: (event: PointerInput) => void;
  onHover?: (hovered: boolean) => void;
  /** Which of the `spans` of a clickable text the pointer is on. */
  onSpanHover?: (span: number | undefined) => void;
  onFiles?: Files;
  givesFiles?: () => GivenFiles;
  onVisibility?: (visible: boolean) => void;
  onLayout?: (width: number, height: number) => void;
  placed?: boolean;
  represents?: number[];
  /** Whether Tab and the arrow keys reach this control. Clickable controls with a role are reachable on their own. */
  focusable?: boolean;
  /** One Tab stop for everything inside, with the arrow keys moving between its controls. */
  focusGroup?: boolean;
  /** Keeps the focus inside while this view is on screen, and gives it back afterwards. */
  focusScope?: boolean;
  /** Draws the focus ring of the control this is in around this view. `false` on the control itself leaves it without one. */
  focusRing?: boolean | (() => boolean);
  /** A field that needs Enter, Space and the arrow keys for itself. */
  typing?: boolean;
  onFocus?: (focused: boolean) => void;
  /** Keys pressed while this control has the focus. Return `true` for the ones it used. */
  onFocusKey?: (key: Key) => boolean | void;
  /** Scrolls what lies between these distances from this view's top into sight. */
  onReveal?: (top: number, bottom: number) => void;
  /** The text of this view in pieces that can look different. Takes the place of its children. */
  spans?: TextSpan[] | (() => TextSpan[]);
  /** Lets the text in this view be selected, marked in this color. */
  selectable?: Color | (() => Color);
  children?: Child;
}

export interface TextSpan extends Omit<Span, "color"> {
  color?: Color;
}
