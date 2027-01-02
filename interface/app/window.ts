import { createSignal, onCleanup } from "../core/signals.ts";
import type { Screen } from "../core/native.ts";
import { command } from "./commands.ts";

const [screenSize, setScreenSize] = createSignal<Screen>({ width: 0, height: 0 });
const [keyboardHere, setKeyboardHere] = createSignal(false);
const [inSight, setInSight] = createSignal(true);

adler.screen = (width, height) =>
  setScreenSize((previous) => (previous.width === width && previous.height === height ? previous : { width, height }));
adler.windowFocusEvent = setKeyboardHere;
adler.windowShownEvent = setInSight;

/** The size of the screen the window is on. */
export const screen = screenSize;
/** Whether one of the app’s own windows is the one being typed in. */
export const windowFocused = keyboardHere;
/** Whether the window can be seen, which it can’t while it’s hidden, minimized or on another workspace, or while the displays are off. */
export const windowShown = inSight;

/** Does to the window what its title bar would. `move` lets the pointer drag it. */
export function windowAction(action: "move" | "minimize" | "toggle-maximize"): void {
  adler.windowAction(action);
}

let closeHandler: (() => void) | undefined;

/** Asks `handler` what to do when the window should close, instead of quitting. */
export function onCloseRequest(handler: () => void): void {
  closeHandler = handler;
  onCleanup(() => {
    if (closeHandler === handler) closeHandler = undefined;
  });
}

/** Closes the window as its close button would. */
export function requestClose(): void {
  (closeHandler ?? quit)();
}

adler.requestClose = requestClose;

/** Takes the window off the screen while the app keeps running, until the app brings it forward again. */
export function hide(): void {
  adler.windowAction("hide");
}

/** Brings the window forward, also when it was hidden. */
export function present(): void {
  void command("adler.present");
}

export function quit(): void {
  adler.quit();
}

/** Opens a link or a `file://` address in the app the person uses for it. */
export function open(uri: string): void {
  adler.open(uri);
}

export type Cursor = "default" | "text" | "pointer" | "crosshair" | "hidden" | "move" | "n-resize" | "s-resize" | "e-resize" | "w-resize" | "ne-resize" | "nw-resize" | "se-resize" | "sw-resize";

export function cursor(shape: Cursor): void {
  adler.cursor(shape);
}

export function refreshHover(): void {
  adler.refreshHover();
}

/** Lets go of an image file that changed, so it is read again. */
export function forgetImage(source: string): void {
  adler.forgetImage(source);
}
