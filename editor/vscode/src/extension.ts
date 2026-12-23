import * as fs from "fs";
import * as path from "path";
import { commands, ExtensionContext, window, workspace } from "vscode";
import { LanguageClient, ServerOptions } from "vscode-languageclient/node";

let client: LanguageClient | undefined;

/** The command running the server: the one of the settings, else the binary of the extension, else earthlyls. */
function server(context: ExtensionContext): ServerOptions {
  const config = workspace.getConfiguration("earthlyls");
  const bundled = context.asAbsolutePath(path.join("server", process.platform === "win32" ? "earthlyls.exe" : "earthlyls"));
  const command = config.get<string>("server.path") || (fs.existsSync(bundled) ? bundled : "earthlyls");
  return { command, args: config.get<string[]>("server.args", []) };
}

async function start(context: ExtensionContext): Promise<void> {
  const options = server(context);
  client = new LanguageClient("earthlyls", "earthlyls", options, {
    documentSelector: [{ scheme: "file", language: "earthfile" }],
  });
  try {
    await client.start();
  } catch (e) {
    const command = "command" in options ? options.command : "";
    window.showErrorMessage(`earthlyls can't start ${command}: ${e}. See the setting earthlyls.server.path.`);
  }
}

/** Stop the server, if it runs: one that failed to start throws when stopped. */
async function stop(): Promise<void> {
  await client?.stop().catch(() => undefined);
}

async function restart(context: ExtensionContext): Promise<void> {
  await stop();
  await start(context);
}

export async function activate(context: ExtensionContext): Promise<void> {
  context.subscriptions.push(
    commands.registerCommand("earthlyls.restart", () => restart(context)),
    workspace.onDidChangeConfiguration((e) => {
      if (e.affectsConfiguration("earthlyls")) {
        void restart(context);
      }
    }),
  );
  await start(context);
}

export function deactivate(): Promise<void> {
  return stop();
}
