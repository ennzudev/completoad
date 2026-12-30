# The name of the app, also used as the window title. Do not translate it.
app-name = Completoad

# Shown when the library has no games.
library-empty = Todavía no hay juegos aquí.

## Window that opens when the library does not. Text between ** is shown in bold.

# A newer version of the app has already used the library.
library-too-new = Tu biblioteca es de una versión más nueva
library-too-new-detail = La usaste con un Completoad más reciente que este. **Tus datos están bien,** solo hace falta actualizar la app para abrirlos.
# Any other reason. The folder is shown below the detail.
library-unavailable = Completoad no pudo abrir tu biblioteca
library-unavailable-detail = El archivo puede estar dañado, abierto en otro programa o sin permiso para leerse. **No borramos nada:** sigue en esta carpeta.

## Connect screen, shown while there is no Steam key.

connect-title = Conecta tu Steam
connect-intro = Completoad trae tus juegos, tus horas y tus logros con una clave de Steam que solo es tuya.
connect-note-key = La clave se guarda en el almacén de contraseñas de tu sistema y solo se le envía a Steam.
connect-note-data = Tus juegos y logros se guardan en este equipo. Completoad no es de Valve ni está afiliada a Steam.
connect-step-open = Abre la página de claves de Steam e inicia sesión.
connect-open-page = Abrir página
# Text between ** is shown in bold. Domain Name and Register are words of the Steam page, which
# is always in English. Do not translate them, and do not translate localhost.
connect-step-register = En **Domain Name** escribe **localhost**, acepta los términos y elige **Register**. Steam puede pedirte confirmar en tu celular.
connect-key = Pega tu clave
connect-profile = Pega el enlace de tu perfil
connect-profile-help = Empieza con steamcommunity.com/id/ o steamcommunity.com/profiles/
connect-submit = Conectar y traer mis juegos
connect-checking = Revisando tu clave…

## Import screen, shown while the games arrive.

import-title = Trayendo tus juegos
import-progress = { $done } de { $total }
import-note = Puedes cerrar la app. Lo que ya llegó queda guardado y después sigues con los que faltan.
import-pause = Steam pidió una pausa. Completoad continúa en { $seconds } s.

## Summary, shown when Steam is connected.

ready-title = Tu Steam está en Completoad
# These three go below a number, which is not part of the text. $count is that number.
ready-games =
    { $count ->
        [one] juego
       *[other] juegos
    }
ready-completed =
    { $count ->
        [one] completado
       *[other] completados
    }
ready-achievements =
    { $count ->
        [one] logro
       *[other] logros
    }
games-left =
    { $count ->
        [one] Falta { $count } juego. Los demás ya están guardados.
       *[other] Faltan { $count } juegos. Los demás ya están guardados.
    }
games-incomplete =
    { $count ->
        [one] { $count } juego llegó incompleto y se quedó como estaba. Sincroniza otra vez para reintentar.
       *[other] { $count } juegos llegaron incompletos y se quedaron como estaban. Sincroniza otra vez para reintentar.
    }

## Buttons.

button-cancel = Cancelar
button-sync = Sincronizar
button-change-key = Cambiar la clave
button-retry = Reintentar
button-continue = Continuar
button-open-again = Intentar otra vez
button-open-folder = Abrir la carpeta
button-download = Descargar la versión nueva
button-close = Cerrar

## Buttons of the window, which a screen reader says.

window-minimize = Minimizar
window-maximize = Maximizar
window-restore = Restaurar

## What kind of notice it is, shown above its text.

notice-error = Error
notice-warning = Advertencia
notice-wait = Espera

## What can go wrong.

problem-key-malformed = Esa no es una clave de Steam. Son 32 letras y números, sin espacios.
problem-profile-unrecognized = Completoad no reconoce ese enlace. Pega el que empieza con steamcommunity.com/id/ o steamcommunity.com/profiles/.
problem-profile-not-found = Steam no encuentra ese perfil. Revisa el enlace.
problem-other-account = Esta biblioteca es de otra cuenta de Steam. Pega el enlace de esa cuenta.
problem-key-rejected = Steam rechazó tu clave. Revísala o crea otra.
problem-profile-private = Steam no deja ver tus juegos. En la privacidad de tu perfil, pon «Detalles de los juegos» en público.
problem-offline = No hay conexión con Steam. Revisa tu internet. Tu biblioteca sigue como estaba.
# When some games are left, the ones before them are already saved.
problem-offline-left =
    { $count ->
        [one] No hay conexión con Steam. Falta { $count } juego; revisa tu internet y continúa.
       *[other] No hay conexión con Steam. Faltan { $count } juegos; revisa tu internet y continúa.
    }
problem-steam-down = Steam no está respondiendo bien. Inténtalo más tarde. Tu biblioteca sigue como estaba.
problem-steam-down-left =
    { $count ->
        [one] Steam no está respondiendo bien. Falta { $count } juego; espera unos minutos y continúa.
       *[other] Steam no está respondiendo bien. Faltan { $count } juegos; espera unos minutos y continúa.
    }
problem-key-not-saved = Completoad no pudo guardar tu clave en este equipo, así que no conectó Steam.
problem-library-not-saved = Completoad no pudo guardar en tu biblioteca. Revisa que haya espacio en el disco.
problem-busy =
    { $count ->
        [one] Steam no deja pedir más por ahora. Falta { $count } juego; espera unos minutos y continúa.
       *[other] Steam no deja pedir más por ahora. Faltan { $count } juegos; espera unos minutos y continúa.
    }
