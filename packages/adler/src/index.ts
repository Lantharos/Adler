export { fluidCloseMs } from "./jsx-runtime.ts";
import { host, type AppAction, type AppInfo, type Edge, type Key, type LayerPlace, type Output, type Place, type Screen, type Toplevel, type ToplevelAction, type Direction, type Workspaces } from "./host.ts";
import { nodes } from "./children.ts";
import type { Child } from "./jsx-runtime.ts";
export { showInk } from "./jsx-runtime.ts";
import { listenModifiers, type Modifiers } from "./inputs.ts";
import { onCleanup, untrack } from "./signals.ts";
import type { Style } from "./style.ts";
import { leaveFocus, moveFocus } from "./focus.ts";
import type { AdlerNode } from "./jsx-runtime.ts";
export { keyboardFocus } from "./focus.ts";

export { batch, createEffect, createMemo, createRoot, createSignal, onCleanup, untrack } from "./signals.ts";
export { For, type ForProps } from "./keyed.ts";
export type { Accessor, Setter } from "./signals.ts";
export type { AdlerNode, Child, CoverProps, DecorationProps, Drag, DrawnLine, Files, GivenFiles, GraphProps, GridFit, GridProps, ImageProps, InkProps, InkSample, LayerProps, PointerInput, PopupProps, ScreenProps, SheetProps, TextSpan, ViewProps } from "./jsx-runtime.ts";
export type { Shadow, Style } from "./style.ts";
export type { GraphView, GridView, InkPen, InkTool } from "./host.ts";
export type { AppAction, AppInfo, Direction, Edge, Key, LayerPlace, Output, Place, Screen, Toplevel, ToplevelAction, Workspaces };
export { activateWorkspace, app, appRunning, apps, controlToplevel, copyFile, cursor, displaysOn, feed, focusLayer, forgetImage, hideLayer, launch, launching, open, measureToplevels, onWorkspacePointed, outputs, post, onCloseRequest, requestClose, quit, refreshHover, revealSession, run, screen, setAppLanguage, showLayer, spawn, stepWorkspace, symbol, toplevels, windowAction, windowFocused, windowShown, workspaces, type Cursor, type Margin } from "./desktop.ts";
export { copyText, pasteText, copyFiles, pasteFiles, canPasteFiles } from "./clipboard.ts";
export { selectAll, selectedText } from "./selection.ts";
export { textInput, type Composition, type EditedText } from "./textInput.ts";
export { measureText, setTextScale, textScale, type Measured } from "./text.ts";
export { holds, places, type PlacedView } from "./places.ts";
export { createSubmenu } from "./submenu.ts";
export { after, every, timeZoneChanged } from "./timers.ts";
export { idle, type IdleHandlers } from "./idle.ts";
export { peek, windowsOver, type Area } from "./overlap.ts";
export { inputMode, type InputMode } from "./inputMode.ts";
export {
  activateInputProperty,
  activateInputSource,
  inputSources,
  type InputProperty,
  type InputSource,
  type InputSources,
  type Modifiers,
} from "./inputs.ts";
export { inhibitShortcuts, lockKeys, shortcut, shortcutKey, type LockKeys, type ShortcutHandlers, type ShortcutOptions } from "./shortcuts.ts";
export { highContrast, scheme, setHighContrast, setPalette, setScheme, tone, withScheme } from "./scheme.ts";
export type { Color, Scheme, Toned } from "./scheme.ts";

export function tw(classes: string): Style {
  throw new Error(`tw("${classes}") runs only through Adler's Tailwind plugin`);
}

export function render(app: () => Child): void {
  untrack(() => nodes(app())).forEach(host.mount);
}

export function setSquareCorners(square: boolean): void {
  host.square(square);
}

/** Gives a control the keyboard. */
export function focusNode(node: AdlerNode, ring = false): void {
  moveFocus(node.id, ring);
}

/** Takes the keyboard from a control if it still has it. */
export function blurNode(node: AdlerNode): void {
  leaveFocus(node.id);
}

export const startFileDrag = host.startFileDrag;

/** Return `true` from the listener to keep Tab from moving the focus. */
export function onKey(listener: (key: Key) => boolean | void): void {
  onCleanup(host.onKey(listener));
}

export function onKeyRelease(listener: (key: Key) => void): void {
  onCleanup(host.onKeyRelease(listener));
}

export function onModifiers(listener: (modifiers: Modifiers) => void): void {
  onCleanup(listenModifiers(listener));
}

export function onScroll(listener: (delta: number, sideways: number) => void): void {
  onCleanup(host.onScroll(listener));
}
export { motion, onSwipe, slideWorkspaces, settleWorkspaces } from "./gestures.ts";
