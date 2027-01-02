import { command } from "./commands.ts";

/** What a dialog for files says and starts with. */
export interface FileDialog {
  /** Left out, it is in the desktop’s own words. */
  title?: string;
  /** What the button that ends the dialog says, such as `Export`. */
  accept?: string;
  /** The kinds of files to choose from and what their names end in, such as `{ Pictures: ["png", "jpg"] }`. The first one is chosen already. */
  filters?: Record<string, string[]>;
  /** The folder it opens in. */
  folder?: string;
  /** The name a new file gets unless the person changes it. */
  name?: string;
}

function choose(what: "file" | "files" | "folder" | "save", dialog: FileDialog): Promise<string[] | null> {
  return command("adler.choose", { what, dialog: { ...dialog, filters: Object.entries(dialog.filters ?? {}) } });
}

/** Lets the person choose a file to open, and gives its path, or null when they cancel. */
export async function chooseFile(dialog: FileDialog = {}): Promise<string | null> {
  return (await choose("file", dialog))?.[0] ?? null;
}

/** Lets the person choose files to open, and gives their paths, or null when they cancel. */
export function chooseFiles(dialog: FileDialog = {}): Promise<string[] | null> {
  return choose("files", dialog);
}

/** Lets the person choose a folder, and gives its path, or null when they cancel. */
export async function chooseFolder(dialog: FileDialog = {}): Promise<string | null> {
  return (await choose("folder", dialog))?.[0] ?? null;
}

/** Asks where to save a new file, and gives the path, or null when they cancel. */
export async function chooseSavePath(dialog: FileDialog = {}): Promise<string | null> {
  return (await choose("save", dialog))?.[0] ?? null;
}

export interface NotificationButton {
  label: string;
  /** The window stays where it is unless this calls `present`. */
  onClick(): void;
}

/** Something to tell the person while they may be doing something else. */
export interface Notification {
  title: string;
  body?: string;
  /** The name it can be closed by. It takes the place of a notification with the same one. */
  id?: string;
  /** The path of a picture in place of the app’s icon, such as the sender’s. */
  icon?: string;
  /** The path of a larger picture, which not every desktop shows. */
  image?: string;
  /** Low ones don’t interrupt, and critical ones stay until they are dismissed. */
  urgency?: "low" | "normal" | "critical";
  silent?: boolean;
  /** Hears the click. The window comes forward by itself. */
  onClick?(): void;
  buttons?: NotificationButton[];
  /** A button the person can write an answer with. Desktops without that give an empty one. */
  reply?: { label: string; placeholder?: string; onReply(text: string): void };
}

/** Shows a notification through the desktop. It stays when the window is hidden or closed, but only a running app hears what the person does with it. */
export function notification({ onClick, buttons = [], reply, ...shown }: Notification): void {
  const hear = ([button, text]: [number | null, string | null]) => {
    if (button === null) onClick?.();
    else if (button < buttons.length) buttons[button]!.onClick();
    else reply!.onReply(text ?? "");
  };
  const answered = onClick || buttons.length || reply;
  void command("adler.notify", {
    shown: { ...shown, buttons: buttons.map(({ label }) => label), reply: reply && [reply.label, reply.placeholder ?? ""] },
    ...(answered && { hear }),
  });
}

/** Takes back the notification with this id. */
export function closeNotification(id: string): void {
  void command("adler.close-notification", { id });
}

/** Shows the desktop’s print dialog, and prints a PDF file, or pictures with a page for each. Gives whether the person did. */
export function print(what: { title?: string } & ({ pdf: string } | { pictures: string[] })): Promise<boolean> {
  return command("adler.print", { ...what });
}
