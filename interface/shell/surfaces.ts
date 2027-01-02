import { host } from "../core/host.ts";
import type { Key, LayerPlace } from "../core/native.ts";
import { createEffect } from "../core/signals.ts";
import { applyStyle } from "../nodes/apply.ts";
import { adopt } from "../nodes/children.ts";
import { elements } from "../nodes/jsx-runtime.ts";
import type { AdlerNode, Child } from "../nodes/props.ts";
import type { Style } from "../nodes/style.ts";

export interface DecorationProps {
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  toplevel: number;
  onMenu?: (x: number, y: number) => void;
  children?: Child;
}

export interface SheetProps {
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  toplevel: number;
  top?: number | (() => number);
  onKey?: (key: Key) => void;
  onColor?: (color: [number, number, number]) => void;
  children?: Child;
}

export interface PreviewProps {
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  toplevel: number;
}

export interface CoverProps {
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  output: number;
  children?: Child;
}

export interface LayerProps {
  class?: string;
  classes?: Style;
  style?: Style | (() => Style);
  place: LayerPlace | (() => LayerPlace);
  onKey?: (key: Key) => void;
  onBlur?: () => void;
  children?: Child;
}

declare module "../nodes/jsx-runtime.ts" {
  namespace JSX {
    interface IntrinsicElements {
      decoration: DecorationProps;
      cover: CoverProps;
      preview: PreviewProps;
      layer: LayerProps;
      sheet: SheetProps;
    }
  }
}

function decoration(props: DecorationProps): AdlerNode {
  const id = host.create();
  const { toplevel, onMenu, children } = props;
  host.decoration(id, toplevel);
  applyStyle(id, props);
  if (onMenu) host.handle(id, "menu", onMenu);
  adopt(id, children);
  return { id };
}

function sheet(props: SheetProps): AdlerNode {
  const id = host.create();
  const { toplevel, top = 0, onKey, onColor, children } = props;
  if (typeof top === "function") createEffect(() => host.sheet(id, toplevel, top()));
  else host.sheet(id, toplevel, top);
  if (onKey) host.onSurfaceKey(id, onKey);
  if (onColor) host.handle(id, "color", (red, green, blue) => onColor([red, green, blue]));
  applyStyle(id, props);
  adopt(id, children);
  return { id };
}

function cover(props: CoverProps): AdlerNode {
  const id = host.create();
  const { output, children } = props;
  host.cover(id, output);
  applyStyle(id, props);
  adopt(id, children);
  return { id };
}

function layer(props: LayerProps): AdlerNode {
  const id = host.create();
  const { place, children } = props;
  if (typeof place === "function") createEffect(() => host.layer(id, place()));
  else host.layer(id, place);
  if (props.onKey) host.onSurfaceKey(id, props.onKey);
  if (props.onBlur) host.handle(id, "blur", props.onBlur);
  applyStyle(id, props);
  adopt(id, children);
  return { id };
}

function preview(props: PreviewProps): AdlerNode {
  const id = host.create();
  host.preview(id, props.toplevel);
  applyStyle(id, props);
  return { id };
}

Object.assign(elements, { decoration, cover, preview, layer, sheet });
