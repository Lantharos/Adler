import { motion } from "../app/look.ts";
import { windowFocused, windowShown } from "../app/window.ts";
import { host } from "../core/host.ts";
import type { Key } from "../core/native.ts";
import { createEffect, createSignal } from "../core/signals.ts";
import { addStop, moveFocus, type Stop } from "../input/focus.ts";
import { shortcutKey } from "../input/keys.ts";
import { applyStyle, describe } from "../nodes/apply.ts";
import type { AccessibleProps, AdlerNode } from "../nodes/props.ts";
import { tone, type Color } from "../nodes/scheme.ts";
import type { Style } from "../nodes/style.ts";
import type { DocumentManners, TextDocument } from "./document.ts";

type Given<T> = T | (() => T);

/** The colors of an editor besides its text’s, which is the one of `style`. */
export interface EditorColors {
  caret?: Color;
  selection?: Color;
  /** Behind the line the caret is in. */
  line?: Color;
  number?: Color;
  /** The number of the line the caret is in. */
  currentNumber?: Color;
  bracket?: Color;
  /** Brackets that nothing closes, and words that are spelled wrong. */
  wrong?: Color;
  found?: Color;
  currentFound?: Color;
  /** Behind other places with the text that is selected. */
  same?: Color;
  placeholder?: Color;
  /** Behind the dots that stand for folded lines. */
  fold?: Color;
}

/** How one kind of text looks that a highlighter found. */
export interface TextLook {
  color?: Color;
  weight?: number;
  italic?: boolean;
}

/** How far an editor is scrolled, in pixels. Heights are close guesses where lines wrap. */
export interface EditorScroll {
  top: number;
  height: number;
  left: number;
  width: number;
  /** How much of it there is room for. */
  visibleWidth: number;
  visibleHeight: number;
}

export interface TextEditorProps extends AccessibleProps {
  class?: string;
  classes?: Style;
  style?: Given<Style>;
  document: Given<TextDocument>;
  /** Breaks lines that are too long to fit. */
  wrap?: Given<boolean>;
  lineNumbers?: Given<boolean>;
  /** Shows arrows next to lines that can fold away what is inside them. */
  folding?: Given<boolean>;
  /** Marks the line the caret is in. */
  currentLine?: Given<boolean>;
  /** Marks the brackets at the caret, and other places with the text that is selected. */
  marks?: Given<boolean>;
  /** How much of the height stays empty below the last line when it is scrolled all the way down, from 0 to 1. */
  roomBelow?: Given<number>;
  /** Shows while there is no text. */
  placeholder?: Given<string>;
  colors?: Given<EditorColors>;
  /** How text looks, by the names a highlighter gives it. */
  looks?: Given<Record<string, TextLook>>;
  /** How the document behaves. Without it, that stays as it is. */
  manners?: Given<DocumentManners>;
  /** Hears every key before the editor does. Return `true` for the ones it used. */
  onKey?: (key: Key) => boolean | void;
  onMenu?: (x: number, y: number) => void;
  onFocus?: (focused: boolean) => void;
  onScroll?: (scroll: EditorScroll) => void;
}

const COLORS: Required<Omit<EditorColors, "caret">> = {
  selection: { light: "#3b82f640", dark: "#60a5fa4d" },
  line: { light: "#0000000a", dark: "#ffffff0a" },
  number: { light: "#00000059", dark: "#ffffff4d" },
  currentNumber: { light: "#000000b3", dark: "#ffffffb3" },
  bracket: { light: "#00000024", dark: "#ffffff29" },
  wrong: { light: "#d92d20", dark: "#f97066" },
  found: { light: "#eab30859", dark: "#eab3084d" },
  currentFound: { light: "#eab308b3", dark: "#eab30899" },
  same: { light: "#0000001a", dark: "#ffffff1f" },
  placeholder: { light: "#00000066", dark: "#ffffff59" },
  fold: { light: "#00000014", dark: "#ffffff1f" },
};
const CARET: Color = { light: "#000000", dark: "#ffffff" };

const given = <T>(value: Given<T> | undefined, without: T): T => (typeof value === "function" ? (value as () => T)() : (value ?? without));

function toned<T extends object>(colors: T): T {
  return Object.fromEntries(Object.entries(colors).map(([name, color]) => [name, color && tone(color)])) as T;
}

/** Shows a document and lets people write in it. */
export function textEditor(props: TextEditorProps): AdlerNode {
  const id = host.create();
  const [focused, setFocused] = createSignal(false);
  const document = () => given(props.document, undefined!);
  applyStyle(id, props);

  const stop: Stop = {
    interactive: true,
    disabled: false,
    checked: false,
    typing: true,
    ring: false,
    onKey: (key) => props.onKey?.(key) || press(key),
    onFocus: (now) => {
      setFocused(now);
      props.onFocus?.(now);
    },
  };
  addStop(id, stop);
  describe(id, { accessibility: props.accessibility ?? { role: "textbox" } }, stop);

  function press(key: Key): boolean {
    if (key.logo) return false;
    return adler.editorKey(id, shortcutKey(key), key.text, key.shift, key.ctrl, key.alt);
  }

  createEffect(() => {
    const looks = Object.entries(given(props.looks, {}));
    host.editor(
      id,
      JSON.stringify({
        document: document().id,
        wrap: given(props.wrap, false),
        lineNumbers: given(props.lineNumbers, false),
        folding: given(props.folding, false),
        currentLine: given(props.currentLine, false),
        marks: given(props.marks, false),
        roomBelow: given(props.roomBelow, 0),
        placeholder: given(props.placeholder, ""),
        follows: !!props.onScroll,
        colors: toned({ caret: CARET, ...COLORS, ...given(props.colors, {}) }),
        runs: Object.fromEntries(looks.map(([name, look]) => [name, { ...look, color: look.color && tone(look.color) }])),
      }),
    );
  });
  if (props.manners) createEffect(() => document().behave(given(props.manners, {})));
  createEffect(() => host.focusEditor(id, focused() && windowFocused(), motion() === "full" && windowShown()));

  for (const event of ["pointer", "click", "hover", "scroll", "smoothScroll", "text"] as const) host.listen(id, event);
  host.handle(id, "press", () => moveFocus(id, false));
  const { onMenu, onScroll } = props;
  if (onMenu) host.on(id, "menu", onMenu);
  if (onScroll) {
    host.handle(id, "scrolled", (top, height, left, width, visibleWidth, visibleHeight) =>
      onScroll({ top, height, left, width, visibleWidth, visibleHeight }),
    );
  }
  return { id };
}

/** Scrolls an editor to a distance from the left or the top. */
export function scrollEditor(editor: AdlerNode, { left, top }: { left?: number; top?: number }): void {
  adler.scrollEditor(editor.id, left, top, false);
}

/** Scrolls an editor further. */
export function scrollEditorBy(editor: AdlerNode, across: number, down: number): void {
  adler.scrollEditor(editor.id, across, down, true);
}
