# earthlyls: language server for earthbuild and earthly

A fast language server for the `Earthfile` of [earthbuild], the maintained fork of [earthly].

![Screenshot of yage Earthfile in Visual Studio Code](https://raw.githubusercontent.com/glehmann/earthlyls/0.5.1/editor/vscode/screenshot.png)

`earthlyls` supports the following LSP features:

* completion
* diagnostics
* document symbol
* goto declaration
* goto definition
* hover
* incremental document update
* references
* semantic tokens
* watch file changes
* workspace symbol

## Running another earthlyls

The extension runs the `earthlyls` it ships with. On a platform without one, it runs `earthlyls` from the `PATH`:
install it with `cargo install earthlyls`, or from [earthlyls’ releases](https://github.com/glehmann/earthlyls/releases).

To run another binary, like one you built, set its path in `earthlyls.server.path`:

```json
"earthlyls.server.path": "/home/me/src/earthlyls/target/debug/earthlyls",
"earthlyls.server.args": ["--verbose"]
```

With `--verbose`, the **earthlyls** output shows the time of each request. The server restarts when these settings
change. To restart it yourself, run **earthlyls: Restart the server** from the Command Palette.

## Performance

How fast?

On a macbook air m1, `earthlyls` loads the 178 `Earthfile` in the `earthly` repository — approximately 10000 lines —
in 51.95ms. A simple "go to definition" runs under a millisecond. A "go to reference", which searchs in all the
`Earthfile` in the workspace, runs in 18.61ms.


## I like earthlyls. How do I say thanks?

Please [give earthlyls a star on GitHub](https://github.com/glehmann/earthlyls).

Contributions are very welcome and every bug report, support request, and feature request helps make earthlyls better.
Thank you :)

## License

`earthlyls` is distributed under the terms of the MIT license.

See [LICENSE](LICENSE) for details.

[earthbuild]:https://earthbuild.dev/
[earthly]:https://earthly.dev/
