<div align="center">

<h1>
  <img src="crates/app/assets/completoad-logo-light.svg#gh-light-mode-only" alt="Completoad" width="380">
  <img src="crates/app/assets/completoad-logo-dark.svg#gh-dark-mode-only" alt="Completoad" width="380">
</h1>

**See what is left in every game.**<br>
A free, open source desktop app for people who finish their games.

[![CI](https://github.com/ennzudev/completoad/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/ennzudev/completoad/actions/workflows/ci.yml)

English · [Español](README.es.md)

<img src=".github/images/shelf-en-light.webp#gh-light-mode-only" alt="The shelf of Completoad: the games to finish first, each with its cover and how many achievements it has, and below them the games at 100%." width="900">
<img src=".github/images/shelf-en-dark.webp#gh-dark-mode-only" alt="The shelf of Completoad: the games to finish first, each with its cover and how many achievements it has, and below them the games at 100%." width="900">

<sub>The app as it is today. The games and their covers are made up for this picture.</sub>

</div>

> [!NOTE]
> Completoad is in early development. There is nothing to download yet, but you can [build it from source](#build-from-source).

## What it does today

- **Brings in your Steam games**, with your hours and your achievements.
- **Stays up to date on its own.** While it is open, it brings in what you played, and once a day it checks the whole library. You can turn this off in Settings.
- **Puts the closest ones first.** The shelf starts with the games that are missing the fewest achievements, and then shows the ones at 100%, the ones you have not started and the ones without achievements.
- **Shows what is missing.** Each game opens with the achievements that you do not have, from the most common to the rarest, and the ones that you do. A secret stays secret until you ask.
- **Keeps together the games you are after.** Pin the ones you want to complete: the menu lists them, and one screen shows only the achievements that you are missing in them. <kbd>Ctrl</kbd> <kbd>B</kbd> closes the menu to make room.
- **Finds anything by its name.** Press <kbd>Ctrl</kbd> <kbd>K</kbd> and write part of the name of a game or an achievement to go straight to it.
- **Remembers when.** It keeps the date and time that Steam gives for each achievement.
- **Speaks English and Spanish**, in light and in dark.
- **Light and fast.** It is written in Rust, opens in under half a second and uses about 70 MB of memory. With 1,000 games, almost the same.<br><sub>Measured at rest on Windows 11 with a Ryzen 7 7800X3D, in December 2026.</sub>

<div align="center">

<img src=".github/images/game-en-light.webp#gh-light-mode-only" alt="The screen of a game: its cover at the left, and at the right the three achievements that are missing, with how many players have each one, and the ones that are unlocked." width="900">
<img src=".github/images/game-en-dark.webp#gh-dark-mode-only" alt="The screen of a game: its cover at the left, and at the right the three achievements that are missing, with how many players have each one, and the ones that are unlocked." width="900">

</div>

## What comes next

- Xbox games. Each store is optional.
- Games from anywhere else, added by hand.

Windows comes first.

## Your data stays with you

There are no accounts and no server. Your library is a file on your computer. Your Steam key is kept in the password store of your system and is only sent to Steam.

## Build from source

On Windows you need:

- [rustup](https://rustup.rs). It installs the right version of Rust the first time you build.
- [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with **Desktop development with C++**, which includes the Windows SDK. The build uses its `fxc.exe` and `rc.exe`.

Then:

```sh
git clone https://github.com/ennzudev/completoad.git
cd completoad
cargo run --release
```

The first build takes a few minutes, because it also compiles GPUI.

## Contribute

To change something or add a language, read [CONTRIBUTING.md](CONTRIBUTING.md).

## Credits

Created by [Ennzu](https://github.com/ennzudev).

The letters are [Figtree](https://github.com/erikdkennedy/figtree), by The Figtree Project Authors, and [Fredoka](https://github.com/hafontia/Fredoka-One), by The Fredoka Project Authors. Both use the SIL Open Font License 1.1.

Completoad is not made by Valve or affiliated with Steam.

## License

[GPL-3.0](LICENSE)
