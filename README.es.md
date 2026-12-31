# Completoad

[English](README.md)

Una app de escritorio gratuita y de código abierto para quienes terminan sus juegos: tu biblioteca, tus logros y lo que te falta, en un solo lugar.

> **Estado:** en desarrollo. Todavía no hay nada que descargar.

## Qué va a hacer

- Traer tus juegos y logros de Steam y Xbox. Cada tienda es opcional.
- Dejarte agregar a mano cualquier otro juego.
- Guardar la fecha y la hora de cada logro.
- Conservar la medalla de un juego que ya terminaste, aunque después le agreguen logros.
- Guardar todo en tu computadora. No hay cuentas ni servidor.

Primero sale para Windows.

## Compilar desde el código

En Windows necesitas:

- [rustup](https://rustup.rs). Instala la versión correcta de Rust la primera vez que compilas.
- [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) con **Desarrollo para el escritorio con C++**, que incluye el SDK de Windows. La compilación usa sus programas `fxc.exe` y `rc.exe`.

Después:

```sh
git clone https://github.com/ennzudev/completoad.git
cd completoad
cargo run --release
```

La primera compilación tarda unos minutos, porque también compila GPUI.

Para cambiar algo o agregar un idioma, lee [CONTRIBUTING.md](CONTRIBUTING.md) (en inglés).

## Créditos

Creado por Ennzu.

Las letras son [Figtree](https://github.com/erikdkennedy/figtree), de The Figtree Project Authors, y [Fredoka](https://github.com/hafontia/Fredoka-One), de The Fredoka Project Authors. Las dos usan la SIL Open Font License 1.1.

## Licencia

[GPL-3.0](LICENSE)
