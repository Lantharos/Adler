import { createEffect, untrack, type Accessor } from "../core/signals.ts";
import { readTopic } from "../core/topics.ts";
import { keyboardFocus } from "../input/focus.ts";

/** What the app was opened with. */
export interface Launch {
  /** Everything after the program's name. */
  arguments: string[];
  /** The full paths of the files to open. */
  files: string[];
  /** The links to open, such as `https://…` or `notes:…`. */
  links: string[];
  /** The folder it was opened from. */
  folder: string;
}

/** What the app was opened with last. It changes when the app is opened again while it runs. */
export const launch = readTopic<Launch>("adler.launch") as Accessor<Launch>;

if (untrack(launch)) keyboardFocus({ light: "#3f6fe8", dark: "#7aa2ff" });

/** What the window kept before the desktop closed it, or undefined when it opens fresh. */
export function restored<T>(): T | undefined {
  return readTopic<T>("adler.restored")();
}

/** Keeps a value for when the desktop brings this window back. Given a function, it keeps what that reads as it changes. */
export function keep(value: unknown): void {
  if (typeof value === "function") createEffect(() => adler.keep(JSON.stringify(value() ?? null)));
  else adler.keep(JSON.stringify(value ?? null));
}
