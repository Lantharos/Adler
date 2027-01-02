import { defineConfig } from "@lantharos/adler/config";

export default defineConfig({
  tailwind: {
    colors: {
      page: { light: "#fdfdfc", dark: "#16181d" },
      bar: { light: "#f1f1ee", dark: "#1e2128" },
      held: { light: "#e5e5e0", dark: "#2a2e37" },
      ink: { light: "#23262d", dark: "#dfe3ea" },
      quiet: { light: "#73777f", dark: "#8b919d" },
      wrong: { light: "#b3261e", dark: "#ff8a7a" },
    },
  },
});
