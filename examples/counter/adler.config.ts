import { defineConfig } from "@lantharos/adler/config";

export default defineConfig({
  tailwind: {
    colors: {
      surface: { light: "#ffffff", dark: "#18181c" },
      raised: { light: "#f0f0f3", dark: "#26262c" },
      lifted: { light: "#e7e7eb", dark: "#2e2e35" },
      pressed: { light: "#dddde2", dark: "#34343c" },
      ink: { light: "#1c1c21", dark: "#f2f2f5" },
      quiet: { light: "#6a6a74", dark: "#9a9aa3" },
      accent: "#3f6fe8",
      "accent-lifted": "#4f7ef2",
    },
  },
});
