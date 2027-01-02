import { watch } from "node:fs";
import { dirname, relative } from "node:path";

import manifest from "../../package.json" with { type: "json" };
import { bundle, problemOf, readConfig, type Built, type Problem, type Request, type Setup } from "./bundle.ts";

/** What `adler-build` and `adler dev` pass on, as JSON in the last argument. */
interface Order extends Request {
  /** The version of the Rust side, which has to be the same. */
  version: string;
  /** Keeps going, and builds again whenever something changes. */
  watch?: boolean;
}

const order = JSON.parse(process.argv.at(-1)!) as Order;

let setup: Setup | undefined;

async function build(): Promise<Built> {
  try {
    if (order.version !== manifest.version) {
      throw new Error(`Adler is ${order.version} in Cargo.toml and ${manifest.version} in package.json. Update the older one`);
    }
    setup ??= await readConfig(order.root);
    return await bundle(order, setup);
  } catch (error) {
    const problems = error instanceof AggregateError ? error.errors.map(problemOf) : [problemOf(error)];
    return { problems, inputs: [], messages: [] };
  }
}

/** One line for each build: what went wrong, what it was made from and how many milliseconds it took since the change. */
function report({ problems, inputs, messages }: Built, took = 0): void {
  console.log(JSON.stringify({ problems: [...new Set(problems.map(readable))], inputs, messages, took }));
}

function readable({ message, file, line, column, text }: Problem): string {
  if (!file) return message;
  const place = `${relative(order.root, file)}:${line}:${column}`;
  if (!text) return `${place} ${message}`;
  const indent = text.length - text.trimStart().length;
  return `${place} ${message}\n    ${text.trim()}\n    ${" ".repeat(Math.max(column! - 1 - indent, 0))}^`;
}

let built = await build();
report(built);

if (order.watch) {
  const watching = new Map<string, { close(): void }>();
  let inputs = new Set<string>();
  let waiting: Timer | undefined;
  let changedAt = 0;

  const follow = () => {
    inputs = built.problems.length > 0 ? inputs.union(new Set(built.inputs)) : new Set(built.inputs);
    const folders = new Set([...inputs].filter((input) => !input.includes("/node_modules/")).map(dirname));
    folders.add(order.root);
    for (const [folder, watcher] of watching) {
      if (folders.has(folder)) continue;
      watcher.close();
      watching.delete(folder);
    }
    for (const folder of folders) {
      if (!watching.has(folder)) watching.set(folder, watch(folder, (_, name) => changed(`${folder}/${name}`)));
    }
  };
  const changed = (path: string) => {
    if (inputs.size > 0 && built.problems.length === 0 && !inputs.has(path)) return;
    if (!setup || setup.inputs.includes(path)) setup = undefined;
    changedAt ||= performance.now();
    clearTimeout(waiting);
    waiting = setTimeout(async () => {
      const since = changedAt;
      changedAt = 0;
      built = await build();
      report(built, performance.now() - since);
      follow();
    }, 10);
  };
  follow();
}
