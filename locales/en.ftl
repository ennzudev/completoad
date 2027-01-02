# The name of the app, also used as the window title. Do not translate it.
app-name = Completoad

# Shown when Steam is connected and the library has no games.
library-empty = There are no games here yet.

## Window that opens when the library does not. Text between ** is shown in bold.

# A newer version of the app has already used the library.
library-too-new = Your library is from a newer version
library-too-new-detail = You used it with a newer Completoad than this one. **Your data is fine,** you only need to update the app to open it.
# Any other reason. The folder is shown below the detail.
library-unavailable = Completoad could not open your library
library-unavailable-detail = The file may be damaged, open in another program or not allowed to be read. **We deleted nothing:** it is still in this folder.

## Connect screen, shown while there is no Steam key.

connect-title = Connect your Steam
connect-intro = Completoad brings in your games, hours and achievements with a Steam key that is yours alone.
connect-note-key = Your key is kept in your system's password store and is only sent to Steam.
connect-note-auto = Completoad updates itself while it is open. You can turn this off in Settings.
connect-note-data = Your games and achievements are saved on this computer. Completoad is not made by Valve or affiliated with Steam.
connect-step-open = Open the Steam key page and sign in.
connect-open-page = Open page
# Text between ** is shown in bold. Domain Name and Register are words of the Steam page, which
# is always in English. Do not translate them, and do not translate localhost.
connect-step-register = In **Domain Name**, type **localhost**, accept the terms and choose **Register**. Steam may ask you to confirm on your phone.
connect-key = Paste your key
connect-profile = Paste the link to your profile
connect-profile-help = It starts with steamcommunity.com/id/ or steamcommunity.com/profiles/
connect-submit = Connect and bring in my games
connect-checking = Checking your key…

## Menu, always at the left of the window.

menu-shelf = Shelf
menu-settings = Settings
# These two take the place of button-sync.
menu-syncing = Syncing
menu-connect-store = Connect a store
# How far a sync of the whole library is, next to menu-syncing.
menu-check-progress = { $done } of { $total }
# The button of the screen with what is missing in the pinned games.
menu-pinned = Pinned
# The same one, as a screen reader and the closed menu say it. $count is how many achievements are missing in all of them.
menu-pinned-left = { $count ->
    [one] Pinned, { $count } achievement to go
   *[other] Pinned, { $count } achievements to go
}
# Goes before the list of the games that the person pinned.
menu-pinned-games = Pinned games
# One of them, as a screen reader says it. $count is how many achievements are missing.
menu-pinned-game = { $count ->
    [one] { $name }, { $count } achievement to go
   *[other] { $name }, { $count } achievements to go
}
# Takes the place of the list.
menu-pinned-empty = None yet.
# The button that leaves only the icons of the menu, and the one that brings the rest back.
# $shortcut is menu-shortcut.
menu-close = Close the menu ({ $shortcut })
menu-open = Open the menu ({ $shortcut })
menu-shortcut = Ctrl B
# The same shortcut on a Mac.
menu-shortcut-mac = ⌘ B
# What the icons say when the menu is closed, if it is not the same as when it is open.
# $shortcut is search-shortcut.
menu-search = Search ({ $shortcut })
menu-sync-last = Sync (last time: { ago })
menu-syncing-count = Syncing, { $done } of { $total }

## The screen of the pinned games.

# Goes after a very large number, which is $missing: how many achievements are missing in all the
# games. $games is how many games there are.
pinned-title = { $missing ->
    [one] achievement
   *[other] achievements
} to finish { $games ->
    [one] { $games } game
   *[other] { $games } games
}
# The same, after a 0.
pinned-title-empty = pinned games
# How many achievements are missing in a game, next to its name.
pinned-missing = { $count ->
    [one] { $count } to go
   *[other] { $count } to go
}
# The same, if they came out after the person completed the game.
pinned-missing-new = { $count ->
    [one] { $count } to go, new
   *[other] { $count } to go, new
}
# The cover of a game, as a screen reader says it.
pinned-open = Open { $name }
# Only a few achievements of each game are shown. These two buttons show all of them, or only a few
# again.
pinned-show-all = Show all { $count }
pinned-show-less = Show less
# Shown while there is no pinned game.
pinned-empty-title = Choose what you want to complete
pinned-empty = Open a game from the Shelf and pin it. Here you will see only the achievements that you are missing in those games.
pinned-empty-button = Go to the Shelf

## Search, which opens above any screen that has the menu.

# The field of the menu that opens it, with its shortcut at the right.
search-field = Search
search-shortcut = Ctrl K
# The same shortcut on a Mac.
search-shortcut-mac = ⌘ K
search-placeholder = Find a game or an achievement
# These two go before how many there are.
search-games = Games
search-achievements = Achievements
# Takes the place of how many there are when only some are shown.
search-count = { $shown } of { $total }
# Takes the place of the description of an achievement that is a secret.
search-secret = Secret
# Takes the place of game-progress.
search-no-achievements = No achievements
search-empty = Nothing with that name.
search-error = Completoad could not read your library.

## Shelf. Each section goes before how many games it has.

shelf-to-finish = To finish
shelf-completed = At 100%
shelf-not-started = Not started
shelf-no-achievements = No achievements
# How many achievements of a game are unlocked.
game-progress = { $unlocked } of { $total }
game-left-library = No longer in your Steam
game-not-updated = Not updated
game-no-achievements-yet = Achievements not brought in yet
# Shown while there is no key.
empty-connect-title = Bring in your Steam games
empty-connect = Completoad reads your library, your hours and your achievements with a key of your own, which stays on this computer.

## Screen of one game.

# Goes before detail-missing-order. $count is how many achievements are missing.
detail-missing = Missing
detail-missing-order = { $count ->
    [one] { $count }
   *[other] { $count }, from most to least common
}
# Goes before how many there are.
detail-obtained = Unlocked
achievement-rarity = { $percent }% of players have it
# Button that shows the description of an achievement.
achievement-secret = Secret, reveal
# The same button, as a screen reader says it. $name is the name of the achievement.
achievement-secret-label = Secret, reveal the description of { $name }
# Takes the place of the description if there is none.
achievement-secret-empty = Steam does not give the description.
detail-no-achievements = This game has no achievements.
# These four say when the last achievement was unlocked. { date } and { time } are the texts at the
# end of this section. $count is how many achievements the game has added since then.
detail-completed = Completed on { date }, { time }
detail-completed-approx = Completed on { date }, approximate date
detail-completed-new = { $count ->
    [one] Completed on { date }, { time }. { $count } new achievement came out later.
   *[other] Completed on { date }, { time }. { $count } new achievements came out later.
}
detail-completed-approx-new = { $count ->
    [one] Completed on { date }, approximate date. { $count } new achievement came out later.
   *[other] Completed on { date }, approximate date. { $count } new achievements came out later.
}
detail-needs-sync = Sync to see the descriptions. Until then, we do not know which ones are secret.
# $stars goes from 0 to 5, and $count is how many reviews there are.
detail-reviews = { $stars } ★ from { $count }
detail-hours = { $hours } h played
# Takes the place of detail-hours when it is less than one hour.
detail-minutes = { $minutes } min played
detail-not-updated = It was not updated in the last sync. You see what was saved last.
detail-left-library = It is no longer in your Steam library. Your achievements stay here.
# Goes below game-no-achievements-yet.
detail-no-data-yet = Steam did not deliver them complete. The next sync tries again.
# $day and $month (from 1 to 12) are numbers. Write them in the order of the language.
day = { $month ->
    [1] Jan
    [2] Feb
    [3] Mar
    [4] Apr
    [5] May
    [6] Jun
    [7] Jul
    [8] Aug
    [9] Sep
    [10] Oct
    [11] Nov
   *[12] Dec
} { $day }
# The same with $year, which is also a number.
date = { day }, { $year }
# $hour12 goes from 1 to 12, and $half says am or pm. A language that counts 24 hours uses $hour,
# which goes from 0 to 23.
time = { $hour12 }:{ $minute } { $half ->
    [am] AM
   *[pm] PM
}
# How long ago something was. $unit says now, minutes, hours or days, and $count how many.
ago = { $unit ->
    [now] now
    [minutes] { $count } min ago
    [hours] { $count } h ago
   *[days] { $count } { $count ->
        [one] day
       *[other] days
    } ago
}

## Notices of the menu. They are short, and Settings says more.

import-title = Bringing in your games
# How many games are done.
notice-importing = { $done } of { $total }. You can close the app and continue later.
notice-left-title =
    { $total ->
        [one] { $left } of { $total } game to go
       *[other] { $left } of { $total } games to go
    }
# $time is in minutes and seconds, such as 0:30.
notice-pause = Steam asked for a pause. It continues by itself in { $time }.
notice-connection-lost = The connection to Steam was lost.
notice-steam-down = Steam is not responding properly.
notice-steam-down-title = Steam is not responding
notice-busy = Steam asked to wait. Continue in a few minutes.
# Shown when the app opens and the last sync did not end.
notice-left-reopen = They were left from last time.
notice-offline-title = No internet
notice-offline = What you saved is still here.
# The same when the app syncs on its own.
notice-offline-auto = What you saved is still here. It updates when the connection is back.
notice-key-rejected-title = Steam rejected your key
notice-key-rejected = Your games are still here, but they are not updated.
notice-key-unreadable-title = Your key could not be read
notice-key-unreadable = Paste it again to update your games.
notice-private-title = Your profile is private
notice-private = Steam does not let Completoad read your games.
notice-profile-title = Profile not found
notice-profile = Check the link you pasted.
notice-other-account-title = It is another Steam account
notice-other-account = This library belongs to another account. Nothing changed.
notice-not-saved-title = Could not save
notice-not-saved = Check that there is space on the disk.
notice-not-saved-left =
    { $count ->
        [one] Check that there is space on the disk. { $count } game to go.
       *[other] Check that there is space on the disk. { $count } games to go.
    }
notice-incomplete-title =
    { $count ->
        [one] { $count } incomplete game
       *[other] { $count } incomplete games
    }
notice-incomplete = Steam did not send all of their achievements.

## Settings.

settings-appearance = Appearance
settings-theme = Theme
theme-light = Light
theme-dark = Dark
theme-system = Same as the system
settings-sync = Sync
settings-auto-sync = Sync automatically
settings-auto-sync-detail = When the app opens and every 30 minutes while it is open. Once a day it checks the whole library. It does not interrupt while you play.
settings-full-check = Check the whole library
settings-full-check-detail = Looks for changes in all your games, even the ones you have not opened.
# $when says now, today, yesterday or before. The rest is the same as in day and time.
settings-full-check-last = Last check: { $when ->
    [now] now
    [today] today, { time }
    [yesterday] yesterday, { time }
   *[before] { day }, { time }
}
settings-full-check-progress = Checking { $done } of { $total } { $total ->
    [one] game
   *[other] games
}
settings-full-check-left = It stopped halfway. { $left } of { $total } { $total ->
    [one] game
   *[other] games
} to go.
settings-full-check-wait = You can check when the sync ends.
settings-full-check-off = Turn on a store to check.
# What the button says to a screen reader, while it checks and to continue one that stopped.
settings-full-check-running = Checking the whole library
settings-full-check-continue = Continue the check
settings-stores = Stores
store-steam = Steam
store-last-sync = Last sync: { ago }
store-connected = Connected.
store-not-connected = Not connected.
# The button to sync a store, for a screen reader.
store-sync = Sync { $store }
# The switch of a store, for a screen reader.
store-use = Use { $store }
# What a store says while its switch is off.
store-off = Off. Its games are not updated.
settings-new-key = New Steam key
settings-key-hint = 32 letters and numbers
settings-private-next = Once you change it, come back here and sync.

## What Settings says about a sync.

import-pause = Steam asked for a pause. Completoad will continue in { $seconds } s.
games-left =
    { $count ->
        [one] { $count } game to go. The rest are already saved.
       *[other] { $count } games to go. The rest are already saved.
    }
games-incomplete =
    { $count ->
        [one] { $count } game arrived incomplete and was left as it was. Sync again to retry it.
       *[other] { $count } games arrived incomplete and were left as they were. Sync again to retry them.
    }

## Buttons.

# These two are in the screen of a game.
button-pin = Pin
button-unpin = Unpin
button-cancel = Cancel
button-sync = Sync
button-check = Check
button-checking = Checking
button-change-key = Change key
button-retry = Try again
button-continue = Continue
button-connect-steam = Connect Steam
button-connect = Connect
button-paste-key = Paste the key
button-see-how = See how to change it
button-check-profile = Check the profile
button-check-account = Check the account
button-hide = Hide
button-save = Save
button-get-key = Get a key
button-open-privacy = Open Steam privacy settings
button-open-again = Try again
button-open-folder = Open the folder
button-download = Download the new version
button-close = Close

## Buttons of the window, which a screen reader says.

window-minimize = Minimize
window-maximize = Maximize
window-restore = Restore

## What kind of message it is, shown next to its text when someone connects.

notice-error = Error
notice-wait = Please wait

## What can go wrong. The words between ** are the ones that stand out.

problem-key-malformed = That is not a Steam key. It is 32 letters and numbers, without spaces.
problem-profile-unrecognized = Completoad does not recognize that link. Paste the one that starts with steamcommunity.com/id/ or steamcommunity.com/profiles/.
problem-profile-not-found = **Steam cannot find that profile.** Check the link.
problem-other-account = **This library belongs to another Steam account.** Paste the link to that account.
problem-key-rejected = **Steam rejected your key.** Check it or create another one.
# What the system had was not a key, or it did not let the app read it.
problem-key-unreadable = **Completoad could not read your saved key.** Paste it again.
problem-profile-private = **Steam does not let Completoad see your games.** In your profile's privacy settings, set “Game details” to public.
problem-offline = There is no connection to Steam. Check your internet. Your library is as it was.
# When some games are left, the ones before them are already saved.
problem-offline-left =
    { $count ->
        [one] There is no connection to Steam. { $count } game to go; check your internet and continue.
       *[other] There is no connection to Steam. { $count } games to go; check your internet and continue.
    }
problem-steam-down = Steam is not responding properly. Try again later. Your library is as it was.
problem-steam-down-left =
    { $count ->
        [one] Steam is not responding properly. { $count } game to go; wait a few minutes and continue.
       *[other] Steam is not responding properly. { $count } games to go; wait a few minutes and continue.
    }
problem-key-not-saved = Completoad could not save your key on this computer, so it did not connect Steam.
problem-library-not-saved = **Completoad could not save to your library.** Check that there is space on the disk.
problem-busy =
    { $count ->
        [one] Steam is not taking more requests for now. { $count } game to go; wait a few minutes and continue.
       *[other] Steam is not taking more requests for now. { $count } games to go; wait a few minutes and continue.
    }
