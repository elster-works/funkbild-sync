# Contributing to Funkbild Sync

[Report a bug or suggest a feature](https://github.com/elster-works/funkbild-sync/issues/new/choose). For a security issue, [send a private report](SECURITY.md).

## Run on Linux or macOS

On x86_64 Linux and Apple silicon Macs, use the Nix development shell for Rust and FFmpeg. On Linux it also provides the graphics libraries. Run these commands from the repository root.

```sh
nix develop
cargo run --locked -j 1
```

A normal launch uses your saved account and recording folders. For UI work, start with a sample scene. It uses mock clips and skips the worker, keyring and saved settings.

```sh
cargo build --locked -j 1
target/debug/funkbild-sync --scene folders --size 900x542 --snap /tmp/folders.png
```

On Linux without a GPU, put `VK_DRIVER_FILES="$LAVAPIPE_ICD"` in front to render in software.

The README uses the `folders` and `light` scenes at that size and the default 2× scale. [AGENTS.md](../AGENTS.md) lists the other scenes and explains which modules own sync state.

For a local release build, use `nix build` and open `./result/bin/funkbild-sync`, on macOS `./result/Applications/Funkbild Sync.app`, or run `nix run .`. Use `nix run . -- --tray` to start in the tray.

If you use direnv with Nushell, put `use flake .` in the project's `.envrc` and run `direnv allow`.

## Check a change

Run the checks that cover your change inside `nix develop`.

```sh
python3 scripts/sync-brand.py --check --offline
cargo fmt --check
cargo test --locked -j 1
cargo clippy --locked -j 1 --all-targets -- -D warnings
tests/render.sh
nix flake check
```

Shared brand icons are pinned in [brand.json](../brand.json) to `elster-works/funkbild-brand` and kept checked in locally. Run `python3 scripts/sync-brand.py --sync` to restore the pinned files, or `python3 scripts/sync-brand.py --update [ref]` to pull a newer revision without cloning the brand repository.

The two ignored Rust tests need a [Funkbild](https://github.com/elster-works/funkbild) checkout and `jq`. Run `tests/server.sh` with Funkbild at `../funkbild`, or pass its path as the first argument. The script runs both tests against disposable databases using a Go overlay. It leaves the Funkbild checkout untouched. Funkbild's dev shell is Linux only, so on macOS the script fetches Go and starts a temporary Postgres itself.

## Build the Windows installer

Use PowerShell 7.3 or later, x64 MSVC Rust, Visual Studio C++ Build Tools and the Windows SDK. To build the installer, install NSIS 3 in its default location.

Run `./packaging/windows/build.ps1 -TestOnly` for the unit and headless UI tests. Run `./packaging/windows/build.ps1` for release tests and the installer. Both commands verify the bundled FFmpeg download.

The script embeds the icon and version in the app and writes `target/Funkbild-Sync-<version>-x64-setup.exe`. The [installer workflow](workflows/windows-installer.yml) checks silent installation, the shortcut, registry entry, licenses, FFmpeg and removal.

Pull requests that change the app or its dependencies run [Windows tests](workflows/windows-tests.yml). Changes to Windows packaging or its inputs also trigger the installer workflow. On `main`, app changes run both workflows in parallel so later pull requests can reuse the debug cache. Version tags (`v*`) build the installer. You can also run either workflow manually.

Windows CI compiles with two parallel Cargo jobs. The script defaults to one locally. Both workflows share the [Windows Rust toolchain pin](actions/windows-rust/action.yml).

## Send a pull request

Use a branch name like `fix/tray-icon` and a [Conventional Commit](https://www.conventionalcommits.org/en/v1.0.0/) subject like `fix(tray): keep the transfer visible while paused`. Describe how to reproduce the problem and what you tested. For UI changes, use sample data in screenshots.

For changes to transfers or sign-in, check the failure path too. Sign-in requests exactly `clips:upload_draft` and `clips:read`. Reject partial grants and keep existing upload-only sessions usable until the user approves Library access. Keep archive downloads a separate opt-in. Keep the surviving copy when a clip goes missing, and leave **Restore** and **Re-upload** up to the user.
