# The name of the app, also used as the window title. Do not translate it.
app-name = Completoad

# Shown when Steam is connected and the library has no games.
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
connect-note-auto = Completoad se actualiza sola mientras está abierta. Puedes apagarlo en Ajustes.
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

## Menu, always at the left of the window.

menu-shelf = Estante
menu-settings = Ajustes
# These two take the place of button-sync.
menu-syncing = Sincronizando
menu-connect-store = Conectar una tienda
# How far a sync of the whole library is, next to menu-syncing.
menu-check-progress = { $done } de { $total }
# The button of the screen with what is missing in the pinned games.
menu-pinned = Fijados
# The same one, as a screen reader and the closed menu say it. $count is how many achievements are missing in all of them.
menu-pinned-left = { $count ->
    [one] Fijados, falta { $count } logro
   *[other] Fijados, faltan { $count } logros
}
# Goes before the list of the games that the person pinned.
menu-pinned-games = Juegos fijados
# One of them, as a screen reader says it. $count is how many achievements are missing.
menu-pinned-game = { $count ->
    [one] { $name }, falta { $count } logro
   *[other] { $name }, faltan { $count } logros
}
# Takes the place of the list.
menu-pinned-empty = Todavía ninguno.
# The button that leaves only the icons of the menu, and the one that brings the rest back.
# $shortcut is menu-shortcut.
menu-close = Cerrar el menú ({ $shortcut })
menu-open = Abrir el menú ({ $shortcut })
menu-shortcut = Ctrl B
# The same shortcut on a Mac.
menu-shortcut-mac = ⌘ B
# What the icons say when the menu is closed, if it is not the same as when it is open.
# $shortcut is search-shortcut.
menu-search = Buscar ({ $shortcut })
menu-sync-last = Sincronizar (última vez: { ago })
menu-syncing-count = Sincronizando, { $done } de { $total }

## The screen of the pinned games.

# Goes after a very large number, which is $missing: how many achievements are missing in all the
# games. $games is how many games there are.
pinned-title = { $missing ->
    [one] logro
   *[other] logros
} para cerrar { $games ->
    [one] { $games } juego
   *[other] { $games } juegos
}
# The same, after a 0.
pinned-title-empty = juegos fijados
# How many achievements are missing in a game, next to its name.
pinned-missing = { $count ->
    [one] Falta { $count }
   *[other] Faltan { $count }
}
# The same, if they came out after the person completed the game.
pinned-missing-new = { $count ->
    [one] Falta { $count }, nuevo
   *[other] Faltan { $count }, nuevos
}
# The cover of a game, as a screen reader says it.
pinned-open = Abrir { $name }
# Only a few achievements of each game are shown. These two buttons show all of them, or only a few
# again.
pinned-show-all = Ver los { $count }
pinned-show-less = Ver menos
# Shown while there is no pinned game.
pinned-empty-title = Elige qué quieres completar
pinned-empty = Abre un juego del Estante y fíjalo. Aquí verás solo los logros que te faltan de esos juegos.
pinned-empty-button = Ir al Estante

## Search, which opens above any screen that has the menu.

# The field of the menu that opens it, with its shortcut at the right.
search-field = Buscar
search-shortcut = Ctrl K
# The same shortcut on a Mac.
search-shortcut-mac = ⌘ K
search-placeholder = Busca un juego o un logro
# These two go before how many there are.
search-games = Juegos
search-achievements = Logros
# Takes the place of how many there are when only some are shown.
search-count = { $shown } de { $total }
# Takes the place of the description of an achievement that is a secret.
search-secret = Secreto
# Takes the place of game-progress.
search-no-achievements = Sin logros
search-empty = Nada con ese nombre.
search-error = Completoad no pudo leer tu biblioteca.

## Shelf. Each section goes before how many games it has.

shelf-to-finish = Por cerrar
shelf-completed = Al 100%
shelf-not-started = Sin empezar
shelf-no-achievements = Sin logros
# How many achievements of a game are unlocked.
game-progress = { $unlocked } de { $total }
game-left-library = Ya no está en tu Steam
game-not-updated = Sin actualizar
game-no-achievements-yet = Logros sin traer
# Shown while there is no key.
empty-connect-title = Trae tus juegos de Steam
empty-connect = Completoad lee tu biblioteca, tus horas y tus logros con una clave tuya, que se queda en esta computadora.

## Screen of one game.

# Goes before detail-missing-order. $count is how many achievements are missing.
detail-missing = { $count ->
    [one] Falta
   *[other] Faltan
}
detail-missing-order = { $count ->
    [one] { $count }
   *[other] { $count }, del más común al más raro
}
# Goes before how many there are.
detail-obtained = Ya los tienes
achievement-rarity = Lo tiene el { $percent }%
# Button that shows the description of an achievement.
achievement-secret = Secreto, revelar
# The same button, as a screen reader says it. $name is the name of the achievement.
achievement-secret-label = Secreto, revelar la descripción de { $name }
# Takes the place of the description if there is none.
achievement-secret-empty = Steam no da la descripción.
detail-no-achievements = Este juego no tiene logros.
# These four say when the last achievement was unlocked. { date } and { time } are the texts at the
# end of this section. $count is how many achievements the game has added since then.
detail-completed = Completado el { date }, { time }
detail-completed-approx = Completado el { date }, fecha aproximada
detail-completed-new = { $count ->
    [one] Completado el { date }, { time } Después salió { $count } logro nuevo.
   *[other] Completado el { date }, { time } Después salieron { $count } logros nuevos.
}
detail-completed-approx-new = { $count ->
    [one] Completado el { date }, fecha aproximada. Después salió { $count } logro nuevo.
   *[other] Completado el { date }, fecha aproximada. Después salieron { $count } logros nuevos.
}
detail-needs-sync = Sincroniza para ver las descripciones. Antes de eso no sabemos cuáles son secretas.
# $stars goes from 0 to 5, and $count is how many reviews there are.
detail-reviews = { $stars } ★ de { $count }
detail-hours = { $hours ->
    [one] { $hours } h jugada
   *[other] { $hours } h jugadas
}
# Takes the place of detail-hours when it is less than one hour.
detail-minutes = { $minutes ->
    [one] { $minutes } min jugado
   *[other] { $minutes } min jugados
}
detail-not-updated = No se actualizó en la última sincronización. Ves lo último que se guardó.
detail-left-library = Ya no está en tu biblioteca de Steam. Tus logros se quedan aquí.
# Goes below game-no-achievements-yet.
detail-no-data-yet = Steam no los entregó completos. Se intenta otra vez en la próxima sincronización.
# $day and $month (from 1 to 12) are numbers. Write them in the order of the language.
day = { $day } { $month ->
    [1] ene
    [2] feb
    [3] mar
    [4] abr
    [5] may
    [6] jun
    [7] jul
    [8] ago
    [9] sep
    [10] oct
    [11] nov
   *[12] dic
}
# The same with $year, which is also a number.
date = { day } { $year }
# $hour12 goes from 1 to 12, and $half says am or pm. A language that counts 24 hours uses $hour,
# which goes from 0 to 23.
time = { $hour12 }:{ $minute } { $half ->
    [am] a.m.
   *[pm] p.m.
}
# How long ago something was. $unit says now, minutes, hours or days, and $count how many.
ago = { $unit ->
    [now] ahora
    [minutes] hace { $count } min
    [hours] hace { $count } h
   *[days] hace { $count } { $count ->
        [one] día
       *[other] días
    }
}

## Notices of the menu. They are short, and Settings says more.

import-title = Trayendo tus juegos
# How many games are done.
notice-importing = { $done } de { $total }. Puedes cerrar la app y seguir después.
notice-left-title =
    { $left ->
        [one] Falta { $left } de { $total } { $total ->
            [one] juego
           *[other] juegos
        }
       *[other] Faltan { $left } de { $total } juegos
    }
# $time is in minutes and seconds, such as 0:30.
notice-pause = Steam pidió una pausa. Sigue sola en { $time }.
notice-connection-lost = Se cortó la conexión con Steam.
notice-steam-down = Steam no está respondiendo bien.
notice-steam-down-title = Steam no responde bien
notice-busy = Steam pidió esperar. Continúa en unos minutos.
# Shown when the app opens and the last sync did not end.
notice-left-reopen = Quedaron pendientes la última vez.
notice-offline-title = Sin internet
notice-offline = Lo guardado sigue aquí.
# The same when the app syncs on its own.
notice-offline-auto = Lo guardado sigue aquí. Se actualiza cuando vuelva.
notice-key-rejected-title = Steam rechazó tu clave
notice-key-rejected = Tus juegos siguen aquí, pero no se actualizan.
notice-key-unreadable-title = No se pudo leer tu clave
notice-key-unreadable = Pégala otra vez para actualizar tus juegos.
notice-private-title = Tu perfil es privado
notice-private = Steam no deja leer tus juegos.
notice-profile-title = Perfil no encontrado
notice-profile = Revisa el enlace que pegaste.
notice-other-account-title = Es otra cuenta de Steam
notice-other-account = Esta biblioteca es de otra cuenta. No se cambió nada.
notice-not-saved-title = No se pudo guardar
notice-not-saved = Revisa que haya espacio en el disco.
notice-not-saved-left =
    { $count ->
        [one] Revisa que haya espacio en el disco. Falta { $count } juego.
       *[other] Revisa que haya espacio en el disco. Faltan { $count } juegos.
    }
notice-incomplete-title =
    { $count ->
        [one] { $count } juego incompleto
       *[other] { $count } juegos incompletos
    }
notice-incomplete = Steam no entregó todos sus logros.

## Settings.

settings-appearance = Apariencia
settings-theme = Tema
theme-light = Claro
theme-dark = Oscuro
theme-system = Igual que el sistema
settings-sync = Sincronización
settings-auto-sync = Sincronizar automáticamente
settings-auto-sync-detail = Al abrir la app y cada 30 minutos mientras esté abierta. Una vez al día revisa toda la biblioteca. No interrumpe mientras juegas.
settings-full-check = Revisar toda la biblioteca
settings-full-check-detail = Busca cambios en todos tus juegos, también en los que no has abierto.
# $when says now, today, yesterday or before. The rest is the same as in day and time.
settings-full-check-last = Última revisión: { $when ->
    [now] ahora
    [today] hoy, { time }
    [yesterday] ayer, { time }
   *[before] { day }, { time }
}
settings-full-check-progress = Revisando { $done } de { $total } { $total ->
    [one] juego
   *[other] juegos
}
settings-full-check-left = Se quedó a medias. { $left ->
    [one] Falta
   *[other] Faltan
} { $left } de { $total } { $total ->
    [one] juego
   *[other] juegos
}.
settings-full-check-wait = Podrás revisar cuando termine la sincronización.
settings-full-check-off = Enciende una tienda para poder revisar.
# What the button says to a screen reader, while it checks and to continue one that stopped.
settings-full-check-running = Revisando toda la biblioteca
settings-full-check-continue = Continuar la revisión
settings-stores = Tiendas
store-steam = Steam
store-last-sync = Última sincronización: { ago }
store-connected = Conectada.
store-not-connected = Sin conectar.
# The button to sync a store, for a screen reader.
store-sync = Sincronizar { $store }
# The switch of a store, for a screen reader.
store-use = Usar { $store }
# What a store says while its switch is off.
store-off = Apagada. Sus juegos no se actualizan.
settings-new-key = Clave nueva de Steam
settings-key-hint = 32 letras y números
settings-private-next = Cuando lo cambies, vuelve aquí y sincroniza.

## What Settings says about a sync.

import-pause = Steam pidió una pausa. Completoad continúa en { $seconds } s.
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

# These two are in the screen of a game.
button-pin = Fijar
button-unpin = Quitar de Fijados
button-cancel = Cancelar
button-sync = Sincronizar
button-check = Revisar
button-checking = Revisando
button-change-key = Cambiar la clave
button-retry = Reintentar
button-continue = Continuar
button-connect-steam = Conectar Steam
button-connect = Conectar
button-paste-key = Pegar la clave
button-see-how = Ver cómo cambiarlo
button-check-profile = Revisar el perfil
button-check-account = Revisar la cuenta
button-hide = Ocultar
button-save = Guardar
button-get-key = Sacar una clave
button-open-privacy = Abrir la privacidad de Steam
button-open-again = Intentar otra vez
button-open-folder = Abrir la carpeta
button-download = Descargar la versión nueva
button-close = Cerrar

## Buttons of the window, which a screen reader says.

window-minimize = Minimizar
window-maximize = Maximizar
window-restore = Restaurar

## What kind of message it is, shown next to its text when someone connects.

notice-error = Error
notice-wait = Espera

## What can go wrong. The words between ** are the ones that stand out.

problem-key-malformed = Esa no es una clave de Steam. Son 32 letras y números, sin espacios.
problem-profile-unrecognized = Completoad no reconoce ese enlace. Pega el que empieza con steamcommunity.com/id/ o steamcommunity.com/profiles/.
problem-profile-not-found = **Steam no encuentra ese perfil.** Revisa el enlace.
problem-other-account = **Esta biblioteca es de otra cuenta de Steam.** Pega el enlace de esa cuenta.
problem-key-rejected = **Steam rechazó tu clave.** Revísala o crea otra.
# What the system had was not a key, or it did not let the app read it.
problem-key-unreadable = **Completoad no pudo leer tu clave guardada.** Pégala otra vez.
problem-profile-private = **Steam no deja ver tus juegos.** En la privacidad de tu perfil, pon «Detalles de los juegos» en público.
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
problem-library-not-saved = **Completoad no pudo guardar en tu biblioteca.** Revisa que haya espacio en el disco.
problem-busy =
    { $count ->
        [one] Steam no deja pedir más por ahora. Falta { $count } juego; espera unos minutos y continúa.
       *[other] Steam no deja pedir más por ahora. Faltan { $count } juegos; espera unos minutos y continúa.
    }
