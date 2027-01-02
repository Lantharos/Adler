import type { DocumentState } from "../edit/document.ts";
import type { Style } from "../nodes/style.ts";
import type { InputSource, ListedProperty } from "../shell/inputSources.ts";

export interface InkPen {
  color: string;
  width: number;
  opacity?: number;
  pressure?: boolean;
  beneath?: boolean;
}

/** A piece of a text that looks different from the rest, or can be clicked on its own. */
export interface Span {
  text: string;
  weight?: number;
  color?: string;
  mono?: boolean;
  italic?: boolean;
}

export type InkTool = InkPen | "eraser" | null;

/** Which text in cells to show, and how. */
export interface GridView {
  /** The number the program gives its text under. */
  source: number;
  fontFamily?: string;
  fontSize: number;
  lineHeight?: number;
  caret?: "solid" | "hollow" | "hidden";
}

/** A line through numbers, from the oldest to the newest. */
export interface GraphLine {
  /** What is null leaves a gap. */
  values: ArrayLike<number | null>;
  color: string;
  /** How strongly the color fills what is under the line, from 0 to 1. */
  fill?: number;
}

/** Numbers that keep arriving, drawn as lines. */
export interface GraphView {
  /** The first is on top. */
  lines: GraphLine[];
  /** How many values there is room for. */
  points: number;
  /** The value at the top. */
  most: number;
  /** How many values ever arrived, by which the lines know how far to slide. */
  count: number;
  width?: number;
  /** Whether the lines slide along as values arrive. */
  slides?: boolean;
}

export type Edge = "top" | "right" | "bottom" | "left";

export interface LayerPlace {
  output?: number;
  level?: "background" | "bottom" | "top" | "overlay";
  anchor?: Edge[];
  width: number;
  height: number;
  exclusiveZone?: number;
  overLock?: boolean;
  boardNote?: number;
  margin?: [number, number, number, number];
  input?: boolean;
  passive?: [number, number, number, number];
  keyboard?: "none" | "onDemand" | "exclusive";
}

export interface Key {
  key: string;
  text: string | null;
  /** Which key it is on the keyboard, whatever the layout, as the kernel numbers them. */
  code: number;
  /** What the key types without any modifiers. */
  base: string | null;
  shift: boolean;
  ctrl: boolean;
  alt: boolean;
  logo: boolean;
  pressed: boolean;
  repeat: boolean;
}

export interface Screen {
  width: number;
  height: number;
}

export interface Output extends Screen {
  x: number;
  y: number;
  id: number;
  main: boolean;
  name: string;
  description: string;
}

export interface AppAction {
  id: string;
  name: string;
}

export interface AppInfo {
  id: string;
  name: string;
  genericName: string;
  description: string;
  keywords: string[];
  actions: AppAction[];
  icon: string;
  file: string;
  launchable: boolean;
  opensFiles: boolean;
  categories: string[];
}

export interface Toplevel {
  id: number;
  identifier: string;
  title: string;
  appId: string;
  name: string;
  icon: string;
  windowIcon: string;
  activated: boolean;
  minimized: boolean;
  decorated: boolean;
  maximized: boolean;
  alwaysOnTop: boolean;
  urgent: boolean;
  x11: boolean;
  enlarged: boolean;
  output: number;
  fullscreen: boolean;
  game: boolean;
  notResponding: boolean;
  sticky: boolean;
  workspace: number | null;
  displays: Direction[];
  tileable: boolean;
  workArea: Omit<Place, "output"> | null;
  interaction: (Omit<Place, "output"> & { edges: number; columns: number; rows: number }) | null;
  place: Place | null;
  pid: number | null;
}

export type Direction = "up" | "down" | "left" | "right";

export interface Workspaces {
  count: number;
  active: number;
}

export interface Place {
  output: number;
  x: number;
  y: number;
  width: number;
  height: number;
}

export type ToplevelAction = "move" | "resize" | "float" | "park" | `${"tile" | "snap"}:${number},${number},${number},${number}` | "activate" | "minimize" | "maximize" | "unmaximize" | "alwaysOnTop" | "notAlwaysOnTop" | "close" | "wait" | "forceQuit" | "sticky" | "notSticky" | `workspace:${number}` | `display:${Direction}`;

interface Native {
  flush(ops: unknown[]): void;
  log(message: string): void;
  failed(error: unknown): void;
  command(call: number, name: string, values: string, bytes: (string | Uint8Array)[]): void;
  keep(json: string): void;
  toplevel(id: number, action: ToplevelAction): void;
  app(appId: string): AppInfo;
  appRunning(program: string): string | null;
  apps(): AppInfo[];
  appLanguage(tag: string): void;
  symbol(name: string): string;
  windowAction(action: "move" | "minimize" | "toggle-maximize" | "hide"): void;
  quit(): void;
  spawn(command: string[]): void;
  run(command: string[]): void;
  post(topic: string, json: string): void;
  layer(width: number | null, height?: number, exclusiveZone?: number, top?: number, right?: number, bottom?: number, left?: number): void;
  launch(appId: string, uris: string[], action?: string): void;
  open(uri: string): void;
  giveFiles(uris: string[], icon?: string): void;
  copyText(text: string): void;
  copyFiles(uris: string[], cut: boolean): void;
  paste(id: number, files: boolean): void;
  editText(caretNode: number, text?: string, caret?: number, anchor?: number, secret?: boolean): void;
  /** Does what a key is for in an editor, and says whether that was anything. */
  editorKey(node: number, key: string, text: string | null, shift: boolean, ctrl: boolean, alt: boolean): boolean;
  scrollEditor(node: number, left: number | undefined, top: number | undefined, further: boolean): void;
  openDocument(text: string): number;
  document(id: number, act: string): unknown;
  copyFile(path: string, mime: string): void;
  forgetImage(source: string): void;
  revealSession(): void;
  focusLayer(id: number): void;
  cursor(shape: string): void;
  refreshHover(): void;
  measureToplevels(): void;
  activateInputSource(index: number): void;
  activateInputProperty(key: string, checked: boolean): void;
  timer(milliseconds: number): number;
  cancelTimer(id: number): void;
  timeZoneChanged(): void;
  shortcut(id: number, accelerator: string, unmaskable: boolean, lockScreen: boolean, repeats: boolean): void;
  idle(id: number, milliseconds: number): void;
  unwatchIdle(id: number): void;
  overlap(id: number, output: number, x: number, y: number, width: number, height: number): void;
  unwatchOverlap(id: number): void;
  peek(mode: number): void;
  swipe(id: number, fingers: number, vertical: boolean): void;
  releaseSwipe(id: number): void;
  slideWorkspaces(position: number): void;
  settleWorkspaces(index: number, velocity: number): void;
  workspace(index: number): void;
  stepWorkspace(steps: number): void;
  consumeHeld(id: number, serial: number): void;
  unbindShortcut(id: number): void;
  inhibitShortcuts(on: boolean): void;
  textScale(scale: number): void;
  measureText(text: string, style: Style, maxWidth?: number): Measured;
  places(): number[];
}

export interface Measured {
  width: number;
  height: number;
  inkX: number;
  inkY: number;
  inkWidth: number;
  inkHeight: number;
}

declare global {
  var adler: Native & {
    requestClose(): void;
    /** Takes everything off the screen, so a newer version of the interface can take over. */
    clear(): void;
    /** Where the numbers of calls and channels start when this is such a version. */
    calls?: number;
    unhandled(error: unknown): void;
    deliver(items: unknown[]): void;
    feeds: Record<string, unknown>;
    dispatch(node: number, event: string, ...args: number[]): void;
    inkDrawn(node: number, stroke: number, numbers: Float32Array): void;
    inkErased(node: number, strokes: Uint32Array): void;
    files(node: number, uris: string[], x: number, y: number, internal: boolean): void;
    key(key: Key & { root: number }): void;
    scroll(delta: number, sideways: number): void;
    appsChanged(): void;
    toplevels(changed: (Pick<Toplevel, "id"> & Partial<Toplevel>)[], order: number[] | null): void;
    launching(appIds: string[]): void;
    screen(width: number, height: number): void;
    outputs(outputs: Output[]): void;
    pasted(id: number, mime: string, data: string): void;
    selected(text: string): void;
    composed(before: number, after: number, commit: string, preedit: string, start?: number, end?: number): void;
    selectField(anchor: number, caret: number): void;
    documentState(document: number, state: DocumentState): void;
    suggested(question: number, words: string[]): void;
    emit(topic: string, value: unknown): void;
    fire(timers: number[]): void;
    shortcutEvent(id: number, phase: "pressed" | "released" | "cancelled", output: string | undefined, serial: number): void;
    lockKeys(capsLock: boolean, numLock: boolean): void;
    displaysEvent(on: boolean): void;
    windowFocusEvent(focused: boolean): void;
    windowShownEvent(shown: boolean): void;
    workspacesEvent(count: number, active: number): void;
    swipeEvent(id: number, phase: "begin" | "update" | "end" | "cancel", progress: number, velocity: number): void;
    motionEvent(motion: "full" | "reduced" | "off"): void;
    workspacePointedEvent(active: number, count: number): void;
    idleEvent(id: number, idled: boolean): void;
    overlapEvent(id: number, windows: [number, number, number, number][]): void;
    inputModeEvent(touch: boolean, tablet: boolean, keyboard: boolean, pen: boolean): void;
    inputSourcesEvent(sources: InputSource[], current: number, properties: ListedProperty[]): void;
    modifiersEvent(shift: boolean, ctrl: boolean, alt: boolean, logo: boolean): void;
  };
}
