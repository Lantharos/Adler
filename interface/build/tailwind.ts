import type { BunPlugin } from "bun";
import { dirname, sep } from "node:path";

import { compileClasses, type Theme } from "./classes.ts";

const staticClass = /\bclass="([^"\\\r\n]*)"/g;
const changingClass = /[\s"'}]class\s*=/;
const inlineClasses = /(?<![`"'\w$])(?<!(?<!\.\.)\.)tw\("([^"\\\r\n]*)"\)/g;
const ownFiles = dirname(import.meta.dirname) + sep;

/** A mistake in someone's source, with the place it is at. */
export class SourceError extends Error {
  override readonly name = "SourceError";

  constructor(
    message: string,
    readonly file: string,
    readonly line: number,
    readonly column: number,
    readonly text: string,
  ) {
    super(message);
  }

  static at(source: string, offset: number, file: string, message: string): SourceError {
    const before = source.slice(0, offset).split("\n");
    return new SourceError(message, file, before.length, before.at(-1)!.length + 1, source.split("\n")[before.length - 1]!);
  }
}

/** Turns `class="…"` and `tw("…")` into styles. Mistakes go to `report` when it is there, so the rest of the file is still looked at. */
export function tailwind(theme: Theme = {}, report?: (error: SourceError) => void): BunPlugin {
  const compiled = new Map<string, string>();
  const compile = (classes: string): string => {
    let json = compiled.get(classes);
    if (json === undefined) {
      json = JSON.stringify(compileClasses(classes, theme));
      compiled.set(classes, json);
    }
    return json;
  };
  const wrong = (error: SourceError) => {
    if (!report) throw new Error(`${error.file}:${error.line}:${error.column} ${error.message}`);
    report(error);
  };
  return {
    name: "adler-tailwind",
    setup(build) {
      build.onLoad({ filter: /\.tsx?$/ }, async ({ path }) => {
        if (path.startsWith(ownFiles)) return;
        const tsx = path.endsWith(".tsx");
        const source = await Bun.file(path).text();
        if (!tsx && !source.includes('tw("')) return;
        const hoisted = new Map<string, string>();
        const decls: string[] = [];
        const ref = (classes: string, offset: number): string => {
          let json: string;
          try {
            json = compile(classes);
          } catch (error) {
            wrong(SourceError.at(source, offset, path, (error as Error).message));
            return "{}";
          }
          let id = hoisted.get(json);
          if (id === undefined) {
            id = `__adler_tw_${decls.length}`;
            hoisted.set(json, id);
            decls.push(`const ${id} = ${json};`);
          }
          return id;
        };
        const replace = (text: string): string => {
          const classes = tsx ? new RegExp(`${staticClass.source}|${inlineClasses.source}`, "g") : inlineClasses;
          return text.replace(classes, (_, first: string | undefined, second: string | number | undefined, offset: number) => {
            if (!tsx) return ref(first!, second as number);
            return first === undefined ? ref(second as string, offset) : `classes={${ref(first, offset)}}`;
          });
        };
        const contents = replace(source);
        if (tsx) {
          const changing = changingClass.exec(source.replace(staticClass, (match) => match.replace("class", "_____")));
          if (changing) {
            const message = 'class takes a string written out on one line. Use style with tw("…") for one that changes';
            wrong(SourceError.at(source, changing.index + 1, path, message));
          }
        }
        return { contents: decls.join("") + contents, loader: tsx ? "tsx" : "ts" };
      });
    },
  };
}
