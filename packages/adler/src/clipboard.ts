import { feed } from "./desktop.ts";

const files = feed<boolean>("adler.clipboard.files");
let request = 0;
let pending: ((mime: string, data: string) => void) | undefined;

adler.pasted = (id, mime, data) => {
  if (id !== request) return;
  const receive = pending;
  pending = undefined;
  if (mime) receive?.(mime, data);
};

export function copyText(text: string): void {
  adler.copyText(text);
}

export function pasteText(receive: (text: string) => void): void {
  pending = (_, text) => receive(text);
  adler.paste(++request, false);
}

export function copyFiles(uris: string[], cut = false): void {
  adler.copyFiles(uris, cut);
}

export function canPasteFiles(): boolean {
  return files() ?? false;
}

export function pasteFiles(receive: (uris: string[], cut: boolean) => void): void {
  pending = (mime, data) => {
    const lines = data.split(/\r?\n/);
    const operation = mime === "x-special/gnome-copied-files" ? lines.shift() : "copy";
    const uris = lines.filter(line => /^[a-z][a-z0-9+.-]*:/i.test(line));
    if (uris.length) receive(uris, operation === "cut");
  };
  adler.paste(++request, true);
}
