import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const root = process.cwd();
const pkg = JSON.parse(fs.readFileSync(path.join(root, "package.json"), "utf8"));
const ver = pkg.version;
if (!ver) {
  throw new Error("Missing `version` in browser-extension/package.json");
}

function zipDir(dirName, outZipName) {
  const srcDir = path.join(root, dirName);
  const outZip = path.join(root, outZipName);
  if (!fs.existsSync(srcDir)) {
    throw new Error(`Missing build directory '${dirName}'. Run 'pnpm run build:firefox' first.`);
  }
  fs.rmSync(outZip, { force: true });
  if (process.platform === "win32") {
    execFileSync("powershell", [
      "-NoProfile",
      "-Command",
      `Compress-Archive -Path '${srcDir}\\*' -DestinationPath '${outZip}' -Force`,
    ], { stdio: "inherit" });
  } else {
    execFileSync("zip", ["-r", outZip, "."], { cwd: srcDir, stdio: "inherit" });
  }
  console.log(`Created ${outZipName}`);
}

zipDir("dist", `min-downloader-extension-chrome-${ver}.zip`);
zipDir("dist-firefox", `min-downloader-extension-firefox-${ver}.zip`);
