<div align="center">

<h1>
  <img src="crates/app/assets/completoad-logo-light.svg#gh-light-mode-only" alt="Completoad" width="380">
  <img src="crates/app/assets/completoad-logo-dark.svg#gh-dark-mode-only" alt="Completoad" width="380">
</h1>

**Mira lo que te falta en cada juego.**<br>
Una app de escritorio gratuita y de código abierto para quienes terminan sus juegos.

[![CI](https://github.com/ennzudev/completoad/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/ennzudev/completoad/actions/workflows/ci.yml)

[English](README.md) · Español

<img src=".github/images/shelf-es-light.webp#gh-light-mode-only" alt="El Estante de Completoad: primero los juegos por cerrar, cada uno con su portada y cuántos logros lleva, y debajo los juegos al 100%." width="900">
<img src=".github/images/shelf-es-dark.webp#gh-dark-mode-only" alt="El Estante de Completoad: primero los juegos por cerrar, cada uno con su portada y cuántos logros lleva, y debajo los juegos al 100%." width="900">

<sub>La app como está hoy. Los juegos y sus portadas son inventados para esta imagen.</sub>

</div>

> [!NOTE]
> Completoad está en desarrollo. Todavía no hay nada que descargar, pero puedes [compilarla desde el código](#compilar-desde-el-código).

## Qué hace hoy

- **Trae tus juegos de Steam**, con tus horas y tus logros.
- **Se pone al día sola.** Mientras está abierta, trae lo que jugaste, y una vez al día revisa toda la biblioteca. Puedes apagarlo en Ajustes.
- **Pone primero lo que casi terminas.** El Estante empieza con los juegos a los que les faltan menos logros, y sigue con los que están al 100%, los que no has empezado y los que no tienen logros.
- **Muestra qué te falta.** Cada juego se abre con los logros que no tienes, del más común al más raro, y con los que ya tienes. Un secreto sigue siendo secreto hasta que lo pides.
- **Junta los juegos que persigues.** Fija los que quieres completar: el menú los lista, y una pantalla muestra solo los logros que te faltan de esos juegos. <kbd>Ctrl</kbd> <kbd>B</kbd> cierra el menú para dejar más espacio.
- **Encuentra todo por su nombre.** Oprime <kbd>Ctrl</kbd> <kbd>K</kbd> y escribe parte del nombre de un juego o de un logro para llegar directo a él.
- **Recuerda cuándo.** Guarda la fecha y la hora que Steam da de cada logro.
- **Habla español e inglés**, en claro y en oscuro.
- **Ligera y rápida.** Está hecha en Rust, abre en menos de medio segundo y usa unos 70 MB de memoria. Con 1000 juegos, casi lo mismo.<br><sub>Medido en reposo en Windows 11 con un Ryzen 7 7800X3D, en diciembre de 2026.</sub>

<div align="center">

<img src=".github/images/game-es-light.webp#gh-light-mode-only" alt="La pantalla de un juego: su portada a la izquierda y, a la derecha, los tres logros que faltan, con cuántos jugadores tienen cada uno, y los que ya están." width="900">
<img src=".github/images/game-es-dark.webp#gh-dark-mode-only" alt="La pantalla de un juego: su portada a la izquierda y, a la derecha, los tres logros que faltan, con cuántos jugadores tienen cada uno, y los que ya están." width="900">

</div>

## Qué sigue

- Juegos de Xbox. Cada tienda es opcional.
- Juegos de cualquier otro lado, agregados a mano.

Primero sale para Windows.

## Tus datos se quedan contigo

No hay cuentas ni servidor. Tu biblioteca es un archivo en tu computadora. Tu clave de Steam se guarda en el almacén de contraseñas de tu sistema y solo se envía a Steam.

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

## Contribuir

Para cambiar algo o agregar un idioma, lee [CONTRIBUTING.md](CONTRIBUTING.md) (en inglés).

## Créditos

Creado por [Ennzu](https://github.com/ennzudev).

Las letras son [Figtree](https://github.com/erikdkennedy/figtree), de The Figtree Project Authors, y [Fredoka](https://github.com/hafontia/Fredoka-One), de The Fredoka Project Authors. Las dos usan la SIL Open Font License 1.1.

Completoad no es de Valve ni está afiliada a Steam.

## Licencia

[GPL-3.0](LICENSE)
