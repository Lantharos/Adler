import type { Theme } from "./build/classes.ts";

export type { Theme };

/** What a library adds to the apps that use it. */
export interface AdlerPlugin {
  name: string;
  /** Colors, text sizes and corner radii for class names. */
  tailwind?: Theme;
  /** Constants for the interface, by name. Any value that JSON can hold will do. */
  define?: Record<string, unknown>;
  /** A folder with the library's messages, one folder in it for each language. */
  messages?: string;
  /** More files that change what the plugin makes. */
  watch?: string[];
  /** Plugins for Bun's bundler. */
  bun?: BundlerPlugin[];
}

/** A plugin as Bun takes it, whose types come with `@types/bun`. */
export interface BundlerPlugin {
  name: string;
  setup(build: any): void | Promise<void>;
}

export interface AdlerConfig {
  plugins?: (AdlerPlugin | Promise<AdlerPlugin>)[];
  define?: Record<string, unknown>;
  tailwind?: Theme;
}

/** Describes how an app's interface is built. It is what `adler.config.ts` exports. */
export function defineConfig(config: AdlerConfig): AdlerConfig {
  return config;
}
