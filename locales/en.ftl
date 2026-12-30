# The name of the app, also used as the window title. Do not translate it.
app-name = Completoad

# Shown when the library has no games.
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

## Import screen, shown while the games arrive.

import-title = Bringing in your games
import-progress = { $done } of { $total }
import-note = You can close the app. What has arrived is saved, and you can continue with the rest later.
import-pause = Steam asked for a pause. Completoad will continue in { $seconds } s.

## Summary, shown when Steam is connected.

ready-title = Your Steam is in Completoad
# These three go below a number, which is not part of the text. $count is that number.
ready-games =
    { $count ->
        [one] game
       *[other] games
    }
ready-completed = completed
ready-achievements =
    { $count ->
        [one] achievement
       *[other] achievements
    }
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

button-cancel = Cancel
button-sync = Sync
button-change-key = Change key
button-retry = Try again
button-continue = Continue
button-open-again = Try again
button-open-folder = Open the folder
button-download = Download the new version
button-close = Close

## Buttons of the window, which a screen reader says.

window-minimize = Minimize
window-maximize = Maximize
window-restore = Restore

## What kind of notice it is, shown above its text.

notice-error = Error
notice-warning = Warning
notice-wait = Please wait

## What can go wrong.

problem-key-malformed = That is not a Steam key. It is 32 letters and numbers, without spaces.
problem-profile-unrecognized = Completoad does not recognize that link. Paste the one that starts with steamcommunity.com/id/ or steamcommunity.com/profiles/.
problem-profile-not-found = Steam cannot find that profile. Check the link.
problem-other-account = This library belongs to another Steam account. Paste the link to that account.
problem-key-rejected = Steam rejected your key. Check it or create another one.
problem-profile-private = Steam does not let Completoad see your games. In your profile's privacy settings, set “Game details” to public.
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
problem-library-not-saved = Completoad could not save to your library. Check that there is space on the disk.
problem-busy =
    { $count ->
        [one] Steam is not taking more requests for now. { $count } game to go; wait a few minutes and continue.
       *[other] Steam is not taking more requests for now. { $count } games to go; wait a few minutes and continue.
    }
