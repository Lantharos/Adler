import type { BunPlugin } from "bun";

import { compileClasses, type Theme } from "./compile.ts";

const staticClass = /\bclass="([^"\\\r\n]*)"/g;
const changingClass = /[\s"'}]class\s*=/;
const inlineClasses = /(?<![`"'\w$])(?<!(?<!\.\.)\.)tw\("([^"\\\r\n]*)"\)/g;

export function tailwind(theme: Theme = {}): BunPlugin {
  const compiled = new Map<string, string>();
  const compile = (classes: string): string => {
    let json = compiled.get(classes);
    if (json === undefined) {
      json = JSON.stringify(compileClasses(classes, theme));
      compiled.set(classes, json);
    }
    return json;
  };
  return {
    name: "adler-tailwind",
    setup(build) {
      build.onLoad({ filter: /\.tsx?$/ }, async ({ path }) => {
        if (path.includes("/packages/adler/src/") || path.includes("/packages/adler/tailwind/")) return;
        const tsx = path.endsWith(".tsx");
        const source = await Bun.file(path).text();
        if (!tsx && !source.includes('tw("')) return;
        const hoisted = new Map<string, string>();
        const decls: string[] = [];
        const ref = (classes: string): string => {
          const json = compile(classes);
          let id = hoisted.get(json);
          if (id === undefined) {
            id = `__adler_tw_${decls.length}`;
            hoisted.set(json, id);
            decls.push(`const ${id} = ${json};`);
          }
          return id;
        };
        let contents = source.replace(inlineClasses, (_, classes: string) => ref(classes));
        if (tsx) {
          contents = contents.replace(staticClass, (_, classes: string) => `classes={${ref(classes)}}`);
          const changing = changingClass.exec(contents);
          if (changing) {
            const line = contents.slice(0, changing.index + 1).split("\n").length;
            throw new Error(`${path}:${line} class takes a string written out on one line. Use style with tw("…") for one that changes`);
          }
        }
        if (decls.length > 0) contents = `${decls.join("\n")}\n${contents}`;
        return { contents, loader: tsx ? "tsx" : "ts" };
      });
    },
  };
}
