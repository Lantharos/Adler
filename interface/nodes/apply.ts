import { host } from "../core/host.ts";
import { createEffect } from "../core/signals.ts";
import type { Stop } from "../input/focus.ts";
import type { Accessibility, AccessibleProps } from "./props.ts";
import { resolve, toned } from "./scheme.ts";
import type { Style } from "./style.ts";

export function applyStyle(id: number, { classes, style: own }: { classes?: Style; style?: Style | (() => Style) }) {
  const style = classes && own ? withClasses(classes, own) : (own ?? classes);
  if (typeof style === "function") createEffect(() => host.style(id, resolve(style())));
  else if (style && toned(style)) createEffect(() => host.style(id, resolve(style)));
  else if (style) host.style(id, style);
}

function withClasses(classes: Style, style: Style | (() => Style)): Style | (() => Style) {
  return typeof style === "function" ? () => ({ ...classes, ...style() }) : { ...classes, ...style };
}

const INTERACTIVE = new Set<Accessibility["role"]>(["button", "checkbox", "switch", "link", "menuitem", "slider", "textbox", "radio"]);

export function describe(id: number, props: AccessibleProps, stop?: Stop) {
  const info = props.accessibility;
  if (!info) return;
  const apply = (a: Accessibility) => {
    if (stop) {
      stop.interactive = INTERACTIVE.has(a.role) || !!stop.onKey;
      stop.disabled = !!a.disabled;
      stop.checked = !!a.checked;
    }
    host.accessibility(id, a.role ?? "", a.label ?? "", !!a.disabled, a.checked === undefined ? -1 : Number(a.checked), !!a.hidden, !!stop?.interactive, a.value ?? "");
  };
  if (typeof info === "function") createEffect(() => apply(info()));
  else apply(info);
}
