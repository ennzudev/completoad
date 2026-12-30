# AGENTS.md

Rules for anyone, person or agent, writing code in this repository.

## Commands

- Open the app: `cargo run`. Add `--release` to measure it, and set `COMPLETOAD_DATA_DIR` to another folder first: in release it opens your real library, and the migrations of a branch would change it.
- Test the core alone: `cargo test -p completoad-core`.
- Test everything: `cargo test --workspace`. On Windows it opens the app's window.
- Check before pushing: `cargo fmt --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings`.

## Language

- Commits, issues and pull requests are in English. Commits use [Gitmoji](https://gitmoji.dev) and the imperative mood.
- The app and the README ship in English and Spanish. Change both together.
- No user-facing text is written inside a screen. Every string lives in the language files. Dates, numbers and plurals follow the chosen language.
- The language files are `locales/<tag>.ftl`, in the Fluent format. A new text goes in `text_ids!` in `crates/core/src/i18n.rs` and in the English and Spanish files. A screen asks for it with `Texts::get` and its `TextId`.

## Architecture

- The app is written in Rust, with GPUI for the interface and SQLite for storage.
- The core (storage, sync and languages) does not depend on GPUI. It must build and be tested without it.
- GPUI is pinned to a commit in `Cargo.toml`. Do not move it without measuring the performance limits again.
- Nothing assumes Windows in paths, key storage or shortcuts, even though Windows ships first.

## Saved data

- A migration that is already in `main` is never edited. Add another file in `crates/core/migrations/` and its line in `MIGRATIONS`, in `crates/core/src/library.rs`.
- Every new migration has a test that starts from the version before it, with data in it.
- Dates are saved as seconds since 1970, in UTC.
- `Library::save_achievements` and `Library::finish_game` mark as removed every achievement that they do not receive. Give them the complete list of a game or nothing.

## Keys of a store

- The key of a person is saved only in the password store of the system. It travels only in a header of the calls that need it, and never appears in an address, an error, a log or the library.

## Performance limits

- Under 150 MB of RAM, measured as the private working set: the number Task Manager shows on Windows.
- Under 2% of one CPU core when idle.
- Under 1 second to start.
- No visible stutter when scrolling.

## Tests

- Write the test first.
- Tests never use the network. Store responses are tested with made-up sample data that belongs to nobody.
- Tests never save anything in the password store of the system, or read a real key from it. GPUI has one in memory for them.

## What never goes in this repository

- API keys, tokens or anyone's personal data.
- Game covers, achievement icons or official store logos.
- Paths from someone's own computer.
