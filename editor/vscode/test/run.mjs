// Run test/suite.cjs in VS Code, on a copy of tests/workspace/simple, with the server of EARTHLYLS, the debug build when unset,
// or the binary of the extension when empty. The VS Code of VSCODE_EXECUTABLE, or else a download of the latest; headless:
// Chromium's, or Xvfb's in CI. The extension depends on the one of the Earthfile language, which the test installs first.
import { downloadAndUnzipVSCode, resolveCliArgsFromVSCodeExecutablePath, runTests } from "@vscode/test-electron";
import * as child_process from "child_process";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import { fileURLToPath } from "url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "earthlyls-test-"));
const workspace = path.join(tmp, "workspace");
const extensions = path.join(tmp, "extensions");
fs.cpSync(path.resolve(root, "../../tests/workspace/simple"), workspace, { recursive: true });
fs.mkdirSync(path.join(workspace, ".vscode"));
const server = process.env.EARTHLYLS ?? path.resolve(root, "../../target/debug/earthlyls");
fs.writeFileSync(path.join(workspace, ".vscode/settings.json"), JSON.stringify(server ? { "earthlyls.server.path": server } : {}));
try {
  const vscode = process.env.VSCODE_EXECUTABLE ?? (await downloadAndUnzipVSCode());
  const [cli] = resolveCliArgsFromVSCodeExecutablePath(vscode, { reuseMachineInstall: true });
  const install = ["--extensions-dir", extensions, "--install-extension", "earthly.earthfile-syntax-highlighting"];
  child_process.execFileSync(cli, install, { stdio: "inherit" });
  await runTests({
    vscodeExecutablePath: vscode,
    extensionDevelopmentPath: root,
    extensionTestsPath: path.join(root, "test/suite.cjs"),
    launchArgs: [
      workspace,
      "--disable-workspace-trust",
      "--user-data-dir", path.join(tmp, "user"),
      "--extensions-dir", extensions,
      ...(process.env.DISPLAY ? [] : ["--ozone-platform=headless"]),
    ],
  });
} finally {
  fs.rmSync(tmp, { recursive: true, force: true });
}
