# Contributing to Completoad

Thank you for helping. Issues, pull requests and commits are in English.

## Before you start

Open an issue and wait for an answer before you write code, so your work is not wasted. Typos and translations do not need an issue: send the pull request directly.

[AGENTS.md](AGENTS.md) has the rules for the code. They apply to everyone.

## Build and test

The [README](README.md#build-from-source) lists what to install. These commands run from the root of the repository:

```sh
cargo run                       # open the app
cargo test -p completoad-core   # test the core, without a window
cargo test --workspace          # test everything
```

On Windows, the last one opens the app's window for a moment and closes it.

Before you push, run these commands. CI runs them too, and also checks that the core does not depend on GPUI:

```sh
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

### Where the app keeps its data

In a debug build, the library is `library.db` in the `Completoad Dev` folder: in `%LOCALAPPDATA%` on Windows, `~/.local/share` on Linux and `~/Library/Application Support` on macOS. In release it is in `Completoad`, the folder of the app you use every day.

`COMPLETOAD_DATA_DIR` replaces that folder. Set it before you run a branch in release, or to start with an empty library.

In PowerShell:

```powershell
$env:COMPLETOAD_DATA_DIR = "$env:TEMP\completoad"; cargo run --release
```

In a Unix shell:

```sh
COMPLETOAD_DATA_DIR=/tmp/completoad cargo run --release
```

## Add a language

The texts are in `locales/`, one file per language, in the [Fluent](https://projectfluent.org/fluent/guide/) format. You do not need to change any screen.

1. Copy `locales/en.ftl` to `locales/<tag>.ftl`. The tag is the code of the language, such as `fr`, or `pt-BR` if it is only for one region.
2. Translate what comes after each `=`. Do not change what comes before it. If you leave a text out, delete its line and the app will show it in English.
3. Add one line to the list in `crates/core/src/i18n.rs`, with the tag and the name of the language in that language:

   ```rust
   "fr", "Français", complete: false;
   ```

   `complete: true` makes the tests fail when a text is missing. English and Spanish use it. Leave it as `false` unless you plan to keep the language up to date.
4. Run `cargo test -p completoad-core`. If something is wrong in your file, it says where.
5. Open the app in your language. `COMPLETOAD_LANG` replaces the language of the system.

   In PowerShell:

   ```powershell
   $env:COMPLETOAD_LANG = "fr"; cargo run
   ```

   In a Unix shell:

   ```sh
   COMPLETOAD_LANG=fr cargo run
   ```

## Send your change

1. Fork the repository and create a branch in your fork.
2. Write commits in the imperative mood that start with a [Gitmoji](https://gitmoji.dev), such as `🌐 Add French`.
3. Open a pull request against `main` and fill in the template.
4. Keep the branch up to date with `main` and CI green.

The maintainer reviews and merges every pull request.

There is no contributor license agreement. Your contribution is published under the [license of the project](LICENSE).
