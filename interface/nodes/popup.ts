import { host } from "../core/host.ts";
import type { Key } from "../core/native.ts";
import { createEffect } from "../core/signals.ts";
import { focusEnabled, openLayer } from "../input/focus.ts";
import { applyStyle } from "./apply.ts";
import { adopt } from "./children.ts";
import type { AdlerNode, Child } from "./props.ts";
import type { Style } from "./style.ts";

export const fluidCloseMs = 255;

export interface PopupProps {
  onHover?: (hovered: boolean) => void;
  fluidShape?: "drop" | "sheet";
  fluid?: boolean | (() => boolean | number);
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  side?: "top" | "bottom" | "left" | "right" | "center";
  align?: "start" | "center" | "end";
  gap?: number;
  shift?: number;
  fromCenter?: boolean;
  grab?: boolean;
  onKey?: (key: Key) => void;
  onParentPress?: (target?: string) => void;
  onClose?: () => void;
  children?: Child;
}

export function popup(props: PopupProps): AdlerNode {
  const id = host.create();
  const { side = "bottom", align = "center", gap = 0, shift = 0, fromCenter = false, grab = true, onClose, onHover, children } = props;
  const { fluid } = props;
  const margin = fluid === undefined ? 0 : 8;
  const overlap = margin && gap > 0 ? 2 : 0;
  const place = (open?: boolean | number) => host.popup(id, side, align, gap, overlap, margin, shift, fromCenter, grab, !!props.onParentPress, props.fluidShape === "sheet", open);
  if (typeof fluid === "function") createEffect(() => place(fluid()));
  else place(fluid);
  if (margin) {
    const edge = { top: 2, bottom: 0, left: 1, right: 3, center: 0 }[side];
    const pad = (base: Style): Style => {
      const padding: NonNullable<Style["padding"]> = base.padding ? [...base.padding] : [0, 0, 0, 0];
      for (let i = 0; i < padding.length; i++) padding[i]! += margin;
      if (overlap) padding[edge]! += gap + overlap;
      return { ...base, padding };
    };
    const own = props.style;
    if (typeof own === "function") {
      applyStyle(id, { style: () => pad({ ...props.classes, ...own() }) });
    } else {
      applyStyle(id, { style: pad({ ...props.classes, ...own }) });
    }
  } else applyStyle(id, props);
  if (onHover) host.on(id, "hover", (entered) => onHover(entered === 1));
  if (props.onParentPress) host.onParentPress(id, props.onParentPress);
  if (onClose) host.handle(id, "close", onClose);
  if (props.onKey) host.onSurfaceKey(id, props.onKey, true);
  adopt(id, children);
  if (grab && focusEnabled()) openLayer(id, false);
  return { id };
}
