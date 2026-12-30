# Completoad

[Español](README.es.md)

A free, open source desktop app for people who finish their games: your library, your achievements and what is still missing, in one place.

> **Status:** early development. There is nothing to download yet.

## What it will do

- Bring in your games and achievements from Steam and Xbox. Each one is optional.
- Let you add any other game by hand.
- Keep the date and time of every achievement.
- Keep the medal of a game you finished, even if new achievements are added later.
- Store everything on your own computer. There are no accounts and no server.

Windows comes first.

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

To change something or add a language, read [CONTRIBUTING.md](CONTRIBUTING.md).

## Credits

Created by Ennzu.

The letters are [Figtree](https://github.com/erikdkennedy/figtree), by The Figtree Project Authors, and [Fredoka](https://github.com/hafontia/Fredoka-One), by The Fredoka Project Authors. Both use the SIL Open Font License 1.1.

## License

[GPL-3.0](LICENSE)
