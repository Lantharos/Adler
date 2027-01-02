import { host } from "../core/host.ts";
import { createEffect } from "../core/signals.ts";
import { addGroup, addReveal, addStop, focusEnabled, openLayer, setMark, type Stop } from "../input/focus.ts";
import { applyStyle, describe } from "./apply.ts";
import { adopt, isText } from "./children.ts";
import type { AdlerNode, Drag, PointerInput, TextSpan, ViewProps } from "./props.ts";
import { tone, type Color } from "./scheme.ts";

export function view(props: ViewProps): AdlerNode {
  const id = host.create();
  const { onClick, onMiddleClick, onDrag, onScroll, onMenu, onMove, onHover, onFiles, givesFiles, onLayout, onVisibility, represents, children } = props;
  applyStyle(id, props);
  describe(id, props, focusEnabled() ? listenToFocus(id, props) : undefined);
  if (onClick) host.on(id, "click", onClick);
  if (props.popupTarget) host.popupTarget(id, props.popupTarget);
  if (onMiddleClick) host.on(id, "middleclick", onMiddleClick);
  if (onDrag) listenToDrag(id, onDrag);
  if (onScroll) {
    host.on(id, "scroll", onScroll);
    if (props.smoothScroll) host.listen(id, "smoothScroll");
    if (props.sideways) host.listen(id, "sideways");
  }
  if (onMenu) host.on(id, "menu", onMenu);
  if (onMove) host.on(id, "move", onMove);
  if (props.onPointer) listenToPointer(id, props.onPointer);
  if (onHover) host.on(id, "hover", (entered) => onHover(entered === 1));
  if (onFiles) host.takeFiles(id, (over) => onFiles.hover?.(over), onFiles.drop);
  if (givesFiles) host.giveFiles(id, givesFiles);
  if (onVisibility) host.on(id, "visibility", (shown) => onVisibility(shown === 1));
  if (onLayout) host.on(id, "layout", onLayout);
  if (props.placed) host.listen(id, "place");
  represents?.forEach((toplevel) => host.represent(id, toplevel));
  if (props.onSpanHover) host.handle(id, "spanhover", (span) => props.onSpanHover!(span < 0 ? undefined : span));
  if (props.selectable) markSelectable(id, props.selectable);
  if (props.spans) spell(id, props.spans);
  else if (isText(children)) host.text(id, String(children));
  else adopt(id, children);
  if (props.focusScope && focusEnabled()) openLayer(id, true);
  return { id };
}

function markSelectable(id: number, color: Color | (() => Color)) {
  if (typeof color === "string") host.selectable(id, color);
  else createEffect(() => host.selectable(id, tone(typeof color === "function" ? color() : color)));
}

function spell(id: number, spans: TextSpan[] | (() => TextSpan[])) {
  createEffect(() => {
    const read = typeof spans === "function" ? spans() : spans;
    host.richText(id, read.map((span) => ({ ...span, color: span.color && tone(span.color) })));
  });
}

function listenToFocus(id: number, props: ViewProps): Stop | undefined {
  if (props.focusGroup) addGroup(id);
  const { focusRing } = props;
  if (typeof focusRing === "function") createEffect(() => setMark(id, focusRing()));
  else if (focusRing) setMark(id, true);
  if (props.onReveal) addReveal(id, props.onReveal);
  if (props.focusable === false || !props.accessibility || !(props.onClick || props.onFocus || props.onFocusKey)) return;
  const stop: Stop = {
    interactive: false,
    disabled: false,
    checked: false,
    typing: !!props.typing,
    ring: props.focusRing !== false && !props.typing,
    onKey: props.onFocusKey,
    onFocus: props.onFocus,
  };
  addStop(id, stop);
  return stop;
}

const ACTIONS = ["move", "press", "release", "cancel"] as const;
const BUTTONS = ["left", "middle", "right"] as const;

function listenToPointer(id: number, listener: (event: PointerInput) => void) {
  host.on(id, "pointer", (action, button, x, y) => {
    const pressing = action === 1 || action === 2;
    listener({ action: ACTIONS[action]!, button: pressing ? BUTTONS[button] : undefined, x, y });
  });
}

function listenToDrag(id: number, drag: Drag) {
  host.listen(id, "drag");
  if (drag.start) host.handle(id, "dragstart", drag.start);
  if (drag.move) host.handle(id, "dragmove", drag.move);
  const { end, cancel } = drag;
  if (end) host.handle(id, "dragend", end);
  if (cancel) host.handle(id, "dragcancel", cancel);
  else if (end) host.handle(id, "dragcancel", () => end(0, 0));
}
