import { tailwind } from "@lantharos/adler/tailwind";

const result = await Bun.build({
  entrypoints: ["app/main.tsx"],
  outdir: process.argv[2],
  format: "iife",
  target: "browser",
  minify: true,
  plugins: [
    tailwind({
      colors: {
        surface: "#18181c",
        raised: "#26262c",
        lifted: "#2e2e35",
        pressed: "#34343c",
        line: "#3a3a42",
        ink: "#f2f2f5",
        quiet: "#9a9aa3",
        accent: "#5b8cff",
        "accent-lifted": "#6b97ff",
      },
    }),
  ],
});
if (!result.success) {
  for (const log of result.logs) console.error(log);
  process.exit(1);
}
