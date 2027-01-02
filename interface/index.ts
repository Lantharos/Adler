import { host } from "./core/host.ts";
import { leaveFocus, moveFocus } from "./input/focus.ts";
import type { AdlerNode } from "./nodes/props.ts";
import type { Style } from "./nodes/style.ts";

export { batch, createEffect, createMemo, createRoot, createSignal, onCleanup, untrack } from "./core/signals.ts";
export type { Accessor, Setter } from "./core/signals.ts";
export { CommandError, onUnhandledError } from "./core/attempt.ts";
export { after, every, timeZoneChanged } from "./core/timers.ts";
export type { GraphView, GridView, InkPen, InkTool, Key, Screen } from "./core/native.ts";

export { command, event, topic, topicFromSetup } from "./app/commands.ts";
export { createResource, createTask, type Resource, type Task } from "./app/tasks.ts";
export { keep, launch, restored, type Launch } from "./app/launch.ts";
export { chooseFile, chooseFiles, chooseFolder, chooseSavePath, closeNotification, notification, print, type FileDialog, type Notification, type NotificationButton } from "./app/desktop.ts";
export { messages, render, type AppMessages, type Messages, type MessageValue } from "./app/render.ts";
export { motion } from "./app/look.ts";
export { cursor, forgetImage, hide, onCloseRequest, open, present, quit, refreshHover, requestClose, screen, windowAction, windowFocused, windowShown, type Cursor } from "./app/window.ts";

export { For, type ForProps } from "./nodes/keyed.ts";
export { fluidCloseMs, type PopupProps } from "./nodes/popup.ts";
export { showInk, type DrawnLine, type GraphProps, type GridFit, type GridProps, type ImageProps, type InkProps, type InkSample, type ScreenProps } from "./nodes/drawings.ts";
export type { Accessibility, AdlerNode, Child, Drag, Files, GivenFiles, PointerInput, TextSpan, ViewProps } from "./nodes/props.ts";
export type { Shadow, Style } from "./nodes/style.ts";
export { highContrast, scheme, setHighContrast, setPalette, setScheme, tone, withScheme } from "./nodes/scheme.ts";
export type { Color, Scheme, Toned } from "./nodes/scheme.ts";
export { measureText, setTextScale, textScale, type Measured } from "./nodes/text.ts";

export { createDocument, type DocumentCommand, type DocumentManners, type DocumentState, type FindOptions, type TextDocument } from "./edit/document.ts";
export { scrollEditor, scrollEditorBy, type EditorColors, type EditorScroll, type TextEditorProps, type TextLook } from "./edit/textEditor.ts";

export { keyboardFocus } from "./input/focus.ts";
export { inhibitShortcuts, lockKeys, onKey, onKeyRelease, onModifiers, onScroll, shortcutKey, type LockKeys, type Modifiers } from "./input/keys.ts";
export { canPasteFiles, copyFile, copyFiles, copyText, pasteFiles, pasteText } from "./input/clipboard.ts";
export { selectAll, selectedText } from "./input/selection.ts";
export { textInput, type Composition, type EditedText } from "./input/textInput.ts";
export { holds, places, type PlacedView } from "./input/places.ts";
export { createSubmenu } from "./input/submenu.ts";
export { inputMode, type InputMode } from "./input/inputMode.ts";

/** A style written as Tailwind classes, for `style` and everything else that takes one. */
export function tw(classes: string): Style {
  throw new Error(`tw("${classes}") runs only through Adler's Tailwind plugin`);
}

/** The file of a symbolic icon in the system's icon theme, or an empty string when it has none. */
export function symbol(name: string): string {
  return adler.symbol(name);
}

/** Makes every corner square. */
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
