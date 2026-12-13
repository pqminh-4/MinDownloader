import fs from "node:fs";
import path from "node:path";

const root = process.cwd();
const srcDist = path.join(root, "dist");
const ffDist = path.join(root, "dist-firefox");
const ffManifest = path.join(root, "manifest.firefox.json");

if (!fs.existsSync(srcDist)) {
  throw new Error("dist/ does not exist. Run vite build first.");
}

fs.rmSync(ffDist, { recursive: true, force: true });
fs.cpSync(srcDist, ffDist, { recursive: true });
fs.copyFileSync(ffManifest, path.join(ffDist, "manifest.json"));
console.log("Built Firefox MV3 extension in dist-firefox/");
