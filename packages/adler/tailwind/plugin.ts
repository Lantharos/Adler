import type { BunPlugin } from "bun";

import { compileClasses, type Theme } from "./compile.ts";

const staticClass = /\bclass="([^"]*)"/g;
const inlineClasses = /\btw\("([^"]*)"\)/g;

export function tailwind(theme: Theme = {}): BunPlugin {
  return {
    name: "adler-tailwind",
    setup(build) {
      build.onLoad({ filter: /\.tsx$/ }, async ({ path }) => {
        const source = await Bun.file(path).text();
        const contents = source
          .replace(staticClass, (_, classes: string) => `classes={${JSON.stringify(compileClasses(classes, theme))}}`)
          .replace(inlineClasses, (_, classes: string) => JSON.stringify(compileClasses(classes, theme)));
        return { contents, loader: "tsx" };
      });
    },
  };
}
