# Surfast

A fast, minimal browser for Windows, written in Rust. It draws its own interface and shows pages with WebView2, the engine of Microsoft Edge. Ads and trackers are blocked, also in videos on YouTube.

## Install

Get `Surfast-Setup.exe` from the [latest release](https://github.com/Lemonz0/Surfast/releases/latest). It needs 64-bit Windows 10 or 11 and no administrator. The installer is not signed, so Windows may warn about it: choose **More info** and then **Run anyway**.

An installed browser looks for a new version every hour, and installs it once all its windows are closed. **Settings → About → Check for updates** does both at once. Bookmarks, history and logins are in `%LOCALAPPDATA%\Surfast`, and stay there when Surfast is uninstalled.

## Build

With [Rust](https://rustup.rs) and the C++ build tools of Visual Studio:

```powershell
cargo run --release
```

Such a copy does not update itself, and keeps its data next to the program.

## Release

Raise `version` in `Cargo.toml`, build once so that `Cargo.lock` follows, and commit. Then push a tag with the same version, and GitHub builds and publishes the installer:

```powershell
git tag v0.2.0
git push origin v0.2.0
```

## More

[PLAN.md](PLAN.md) says what is done and why it is built this way, [TODO.md](TODO.md) what is left, and [DESIGN.md](DESIGN.md) how it should look and behave.

## License

[GPL 3](LICENSE). `vendor/rust-glass` is by its own authors, under MIT or Apache 2.0.
