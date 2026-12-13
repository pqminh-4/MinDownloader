import { build, defineConfig, type Plugin } from "vite";

/**
 * Builds `background.js` and `content.js` as self-contained IIFE bundles
 * with zero external ESM chunk imports (required for MV3 content scripts
 * and classic service workers).
 */
function buildExtensionScriptsPlugin(): Plugin {
  return {
    name: "min-downloader-mv3-scripts",
    apply: "build",
    async closeBundle() {
      const scripts: Array<{ entry: string; outFile: string; globalName: string }> = [
        {
          entry: "src/background/index.ts",
          outFile: "background.js",
          globalName: "MinDownloaderBackground",
        },
        {
          entry: "src/content/alt-bypass.ts",
          outFile: "alt-bypass.js",
          globalName: "MinDownloaderAltBypass",
        },
        {
          entry: "src/content/index.ts",
          outFile: "content.js",
          globalName: "MinDownloaderContent",
        },
      ];

      for (const script of scripts) {
        await build({
          configFile: false,
          publicDir: false,
          logLevel: "warn",
          build: {
            outDir: "dist",
            emptyOutDir: false,
            target: "es2022",
            sourcemap: false,
            minify: "esbuild",
            lib: {
              entry: script.entry,
              name: script.globalName,
              formats: ["iife"],
              fileName: () => script.outFile,
            },
            rollupOptions: {
              output: {
                inlineDynamicImports: true,
              },
            },
          },
        });
      }
    },
  };
}

export default defineConfig({
  base: "./",
  publicDir: "public",
  plugins: [buildExtensionScriptsPlugin()],
  build: {
    outDir: "dist",
    emptyOutDir: true,
    target: "es2022",
    sourcemap: false,
    cssCodeSplit: false,
    modulePreload: {
      polyfill: false,
    },
    rollupOptions: {
      input: {
        popup: "popup.html",
      },
      output: {
        entryFileNames: "[name].js",
        chunkFileNames: "chunks/[name].js",
        assetFileNames: (assetInfo) => {
          if (assetInfo.name && assetInfo.name.endsWith(".css")) {
            return "popup.css";
          }
          return "assets/[name][extname]";
        },
      },
    },
  },
});
