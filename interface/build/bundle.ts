import type { PluginBuilder } from "bun";
import { rename } from "node:fs/promises";
import { join, resolve } from "node:path";

import type { AdlerConfig, AdlerPlugin, BundlerPlugin } from "../config.ts";
import { SourceError, tailwind } from "./tailwind.ts";

/** What to build, as `adler-build` and `adler dev` ask for it. */
export interface Request {
  /** The folder with package.json and adler.config.ts. */
  root: string;
  outdir: string;
  /** The file each interface starts with, by its name. */
  entries: Record<string, string>;
  /** Whether the result is for working on the app, with readable code and a source map. */
  development: boolean;
}

export interface Problem {
  message: string;
  file?: string;
  line?: number;
  column?: number;
  /** The line of source it is in. */
  text?: string;
}

export interface Built {
  problems: Problem[];
  /** Every file that decides the result. */
  inputs: string[];
  /** The folders with the messages of plugins, in order. */
  messages: string[];
}

/** What adler.config.ts says. */
export interface Setup {
  config: AdlerConfig;
  plugins: AdlerPlugin[];
  /** The files that decide it. */
  inputs: string[];
}

export async function readConfig(root: string): Promise<Setup> {
  const path = join(root, "adler.config.ts");
  if (!(await Bun.file(path).exists())) return { config: {}, plugins: [], inputs: [] };
  for (const loaded of Object.keys(require.cache)) if (!loaded.includes("/node_modules/")) delete require.cache[loaded];
  const { default: config } = (await import(path)) as { default: AdlerConfig | undefined };
  if (!config) throw new Error(`${path} needs \`export default defineConfig({ … })\``);
  const plugins = await Promise.all(config.plugins ?? []);
  return { config, plugins, inputs: [...(await importsOf(path)), ...plugins.flatMap((plugin) => plugin.watch ?? [])] };
}

/** The files a configuration takes in, which change what it says. */
async function importsOf(path: string): Promise<string[]> {
  const result = await Bun.build({ entrypoints: [path], target: "bun", metafile: true, throw: false });
  return result.success ? Object.keys(result.metafile!.inputs).map((input) => resolve(input)) : [];
}

export async function bundle({ root, outdir, entries, development }: Request, { config, plugins, inputs }: Setup): Promise<Built> {
  const problems: Problem[] = [];
  const themes = [...plugins.map((plugin) => plugin.tailwind), config.tailwind];
  const theme = {
    colors: Object.assign({}, ...themes.map((theme) => theme?.colors)),
    text: merged(themes.map((theme) => theme?.text)),
    radii: merged(themes.map((theme) => theme?.radii)),
  };
  const constants = Object.assign({}, ...plugins.map((plugin) => plugin.define), config.define) as Record<string, unknown>;
  const define = Object.fromEntries(Object.entries(constants).map(([name, value]) => [name, JSON.stringify(value)]));
  const report = (error: SourceError) => problems.push(error);
  const extensions = [...plugins.flatMap((plugin) => plugin.bun ?? []).map((plugin) => reporting(plugin, report)), tailwind(theme, report)];
  const tsconfig = join(root, "tsconfig.json");
  const paths = (await Bun.file(tsconfig).exists()) ? tsconfig : undefined;
  const seen = new Set([...inputs, ...Object.values(entries).map((entry) => resolve(root, entry))]);
  if (paths) seen.add(paths);

  await Promise.all(
    Object.entries(entries).map(async ([name, entry]) => {
      const result = await Bun.build({
        entrypoints: [resolve(root, entry)],
        target: "browser",
        format: "iife",
        minify: !development,
        sourcemap: development ? "external" : "none",
        metafile: true,
        throw: false,
        tsconfig: paths,
        jsx: { runtime: "automatic", importSource: "@lantharos/adler", development: false },
        define,
        plugins: extensions,
      });
      for (const input in result.metafile?.inputs) seen.add(resolve(input));
      problems.push(...result.logs.filter((log) => log.level === "error").map(problemOf));
      if (!result.success || problems.length > 0) return;
      const script = result.outputs.find((output) => output.kind === "entry-point")!;
      const map = result.outputs.find((output) => output.kind === "sourcemap");
      if (map) await write(join(outdir, `${name}.js.map`), withFullPaths(await map.text()));
      await write(join(outdir, `${name}.js`), await script.text());
    }),
  );
  for (const { file } of problems) if (file) seen.add(resolve(file));
  return { problems, inputs: [...seen], messages: plugins.flatMap((plugin) => plugin.messages ?? []) };
}

/** Takes the mistakes a plugin finds before Bun does, which loses their place. The next plugin still looks at the file. */
function reporting(plugin: BundlerPlugin, report: (error: SourceError) => void): BundlerPlugin {
  return {
    name: plugin.name,
    setup(build: PluginBuilder) {
      const onLoad: PluginBuilder["onLoad"] = (constraints, load) =>
        build.onLoad(constraints, async (file) => {
          try {
            return await load(file);
          } catch (error) {
            if ((error as Error).name !== SourceError.name) throw error;
            report(error as SourceError);
          }
        });
      return plugin.setup(new Proxy(build, { get: (target, key) => (key === "onLoad" ? onLoad : Reflect.get(target, key, target)) }));
    },
  };
}

function merged(scales: (Record<string, number> | undefined)[]): Record<string, number> | undefined {
  const given = scales.filter((scale) => scale !== undefined);
  return given.length > 0 ? Object.assign({}, ...given) : undefined;
}

/** Names the sources of a map by their full paths, so it means the same wherever it is. */
function withFullPaths(map: string): string {
  const { sources, mappings } = JSON.parse(map) as { sources: string[]; mappings: string };
  return JSON.stringify({ version: 3, sources: sources.map((source) => resolve(source)), mappings });
}

/** Puts a file in place at once, so whoever watches it never reads half of it. */
async function write(path: string, contents: string): Promise<void> {
  await Bun.write(`${path}.new`, contents);
  await rename(`${path}.new`, path);
}

export function problemOf(thrown: unknown): Problem {
  const { message, position } = thrown as BuildMessage;
  if (!position) return { message };
  return { message, file: position.file, line: position.line, column: position.column, text: position.lineText };
}
