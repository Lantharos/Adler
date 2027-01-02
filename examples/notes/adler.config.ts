import { defineConfig } from "@lantharos/adler/config";

export default defineConfig({
  tailwind: {
    colors: {
      paper: { light: "#fbf8f1", dark: "#1d1b17" },
      field: { light: "#f1ecdf", dark: "#2a2721" },
      hover: { light: "#f4f0e5", dark: "#25221d" },
      ink: { light: "#2b2720", dark: "#f0ebdf" },
      quiet: { light: "#81796a", dark: "#9c9484" },
      wrong: { light: "#b3261e", dark: "#ff8a7a" },
    },
  },
});
