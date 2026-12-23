// The extension in VS Code: the language of the Earthfile, and the hover and the definitions of the server.
const assert = require("assert");
const vscode = require("vscode");

/** The first non-empty result of `f`, tried again until the server answers. */
async function until(f) {
  for (let i = 0; i < 200; i++) {
    const result = await f();
    if (result?.length) {
      return result;
    }
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  throw new Error(`no result of ${f}`);
}

exports.run = async () => {
  const uri = vscode.Uri.joinPath(vscode.workspace.workspaceFolders[0].uri, "Earthfile");
  const doc = await vscode.workspace.openTextDocument(uri);
  await vscode.window.showTextDocument(doc);
  assert.strictEqual(doc.languageId, "earthfile");

  // the documentation of the command under the cursor
  const hovers = await until(() => vscode.commands.executeCommand("vscode.executeHoverProvider", uri, new vscode.Position(0, 0)));
  const text = hovers.flatMap((h) => h.contents).map((c) => c.value ?? c).join("\n");
  assert.ok(text.includes("VERSION"), text);

  // the target of `FROM +rust`
  const at = new vscode.Position(6, 10);
  const definitions = await until(() => vscode.commands.executeCommand("vscode.executeDefinitionProvider", uri, at));
  assert.strictEqual((definitions[0].targetRange ?? definitions[0].range).start.line, 2);
};
