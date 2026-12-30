import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const root = process.cwd();
const pkg = JSON.parse(fs.readFileSync(path.join(root, "package.json"), "utf8"));
const ver = pkg.version || "4.2.0";

function zipDir(dirName, outZipName) {
  const srcDir = path.join(root, dirName);
  const outZip = path.join(root, outZipName);
  if (!fs.existsSync(srcDir)) return;
  fs.rmSync(outZip, { force: true });
  if (process.platform === "win32") {
    const psScript =
      "$items = Get-ChildItem -LiteralPath $env:MIN_ZIP_SRC -Force | Select-Object -ExpandProperty FullName; " +
      "if ($items) { Compress-Archive -LiteralPath $items -DestinationPath $env:MIN_ZIP_OUT -Force }";
    execFileSync(
      "powershell",
      ["-NoProfile", "-Command", psScript],
      {
        stdio: "inherit",
        env: {
          ...process.env,
          MIN_ZIP_SRC: srcDir,
          MIN_ZIP_OUT: outZip,
        },
      }
    );
  } else {
    execFileSync("zip", ["-r", outZip, "."], { cwd: srcDir, stdio: "inherit" });
  }
  console.log(`Created ${outZipName}`);
}

zipDir("dist", `min-downloader-extension-chrome-${ver}.zip`);
zipDir("dist-firefox", `min-downloader-extension-firefox-${ver}.zip`);
