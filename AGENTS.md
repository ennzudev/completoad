# AGENTS.md

Rules for anyone, person or agent, writing code in this repository.

## Language

- Commits, issues and pull requests are in English. Commits use [Gitmoji](https://gitmoji.dev) and the imperative mood.
- The app and the README ship in English and Spanish. Change both together.
- No user-facing text is written inside a screen. Every string lives in the language files. Dates, numbers and plurals follow the chosen language.

## Architecture

- The app is written in Rust, with GPUI for the interface and SQLite for storage.
- The core (storage and sync) does not depend on GPUI. It must build and be tested without it.
- Nothing assumes Windows in paths, key storage or shortcuts, even though Windows ships first.

## Performance limits

- Under 150 MB of RAM.
- Under 2% of one CPU core when idle.
- Under 1 second to start.
- No visible stutter when scrolling.

## Tests

- Write the test first.
- Tests never use the network. Store responses are tested with made-up sample data that belongs to nobody.

## What never goes in this repository

- API keys, tokens or anyone's personal data.
- Game covers, achievement icons or official store logos.
- Paths from someone's own computer.
