import { spawn } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const keyPath = path.join(root, "src-tauri", ".updater", "private.key");
const passwordPath = path.join(root, "src-tauri", ".updater", "password.txt");

if (!existsSync(keyPath) || !existsSync(passwordPath)) {
  console.error("缺少 src-tauri/.updater 下的更新签名密钥，无法生成可安装的更新包。");
  process.exit(1);
}

const command = process.argv.slice(2);
if (command.length === 0) {
  console.error("用法: node scripts/with-signing-key.js <command> [...args]");
  process.exit(1);
}

const child = spawn(command[0], command.slice(1), {
  cwd: root,
  stdio: "inherit",
  shell: process.platform === "win32",
  env: {
    ...process.env,
    TAURI_SIGNING_PRIVATE_KEY: readFileSync(keyPath, "utf8").trim(),
    TAURI_SIGNING_PRIVATE_KEY_PASSWORD: readFileSync(passwordPath, "utf8").trim(),
  },
});

child.on("exit", (code, signal) => {
  if (signal) {
    process.kill(process.pid, signal);
    return;
  }
  process.exit(code ?? 1);
});
