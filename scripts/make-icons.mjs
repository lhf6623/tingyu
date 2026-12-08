// 应用图标的唯一来源：src-tauri/icons/app-icon.svg
//
// 任务栏 / 托盘要用同一张图，所以这里一次生成两样：
//   1. tauri icon 出桌面端整套（icon.ico / icon.icns / 各尺寸 PNG，含 Windows Store 方形图）；
//   2. 把 32px 那张原样复制成 tray.png——托盘读的是固定文件名
//      （src-tauri/src/main.rs 里 include_bytes!），同源才不会两处观感对不上。
//
// 用法：node scripts/make-icons.mjs
import { execFileSync } from "node:child_process";
import { copyFileSync, rmSync } from "node:fs";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const cli = require.resolve("@tauri-apps/cli/tauri.js");

execFileSync(process.execPath, [cli, "icon", "src-tauri/icons/app-icon.svg"], {
  stdio: "inherit",
});

// 顺手清掉 tauri icon 附带的移动端产物：这个仓库只有桌面端。
const mobile = ["src-tauri/icons/android", "src-tauri/icons/ios"];
for (const dir of mobile) {
  rmSync(dir, { recursive: true, force: true });
}

copyFileSync("src-tauri/icons/32x32.png", "src-tauri/icons/tray.png");
console.log("src-tauri/icons/tray.png ← 32x32.png");
