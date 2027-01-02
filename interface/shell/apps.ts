import type { AppInfo } from "../core/native.ts";
import { createSignal } from "../core/signals.ts";

const [appRevision, setAppRevision] = createSignal(0);

adler.appsChanged = () => setAppRevision((revision) => revision + 1);

export function app(appId: string): AppInfo {
  appRevision();
  return adler.app(appId);
}

export function appRunning(program: string): string | null {
  return adler.appRunning(program);
}

export function apps(): AppInfo[] {
  appRevision();
  return adler.apps();
}

export function setAppLanguage(tag: string): void {
  adler.appLanguage(tag);
  adler.appsChanged();
}

/** The file of a symbolic icon in the system's icon theme, or an empty string when it has none. */
export function symbol(name: string): string {
  return adler.symbol(name);
}

/** Starts another app, with files or links for it to open. */
export function launch(appId: string, uris: string[] = [], action?: string): void {
  adler.launch(appId, uris, action);
}

export function spawn(...command: string[]): void {
  adler.spawn(command);
}

/** Runs a command that may open a window, and lets that window come to the front. */
export function run(...command: string[]): void {
  adler.run(command);
}
