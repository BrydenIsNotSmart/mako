# Changelog

## 0.14.0

- **HDR movies need far less of the processor.** The graphics card now turns HDR colors into ordinary ones by itself. On the AMD and NVIDIA cards we tried, that took about a tenth of the processor time. Intel cards use it too if they pass the test at the start, which nobody has tried yet. The log says at the start which one does it ("HDR colours"). If that is the processor on a server in Docker with an NVIDIA card, add `graphics` to `NVIDIA_DRIVER_CAPABILITIES`.
- **Automatic quality.** Movies and episodes step down when the connection cannot keep up, and back up when it can. It is used unless you have picked a quality yourself. On the web and in the Android app.
- **Changing quality, sound or drawn-in subtitles in the browser** no longer stops the movie while the new stream gets ready.
- **Pick a version.** When you have several copies of a movie or episode, such as 4K and 1080p or a director's cut, choose one on its page. Mako remembers it on that device. On Roku, for movies.
- **Search forgives typing mistakes,** takes words in any order, and also looks in descriptions. Add a year to narrow it down.
- **Import from Plex.** Bring what you watched, where you stopped and your movie ratings along, under Settings, Libraries.
- **Backups.** The server copies its database every day and before every update, and lists the copies under Settings, Overview. The README says how to go back to one.
- **Seek pictures** are made several times faster for most files, and wait while somebody starts or converts a video.
- **Opening a title** wakes the drive and reads the beginning, so that it starts sooner.
- Fixed: wide movies, such as 1920x800, stayed at 1080p when you picked 720p.
- Update the server first, then your apps for automatic quality and versions.

## 0.13.2

- **A much faster guide on Android TV.** Holding a button moves exactly one channel or show at a time, shows are loaded before you get there, and the selector no longer jumps to other parts of the page.
- **Samsung, LG and other TVs with a browser.** Up and down in the guide move one channel at a time and stay at the same time of day.
- **Phones.** The guide loads further ahead while you scroll.
- **Stopping a stream** now only blocks that title on the device for a minute, or music if that was playing. Everything else can start right away.
- Update the server for the guide on Samsung and LG TVs and for stopping streams. Update the Android app for the new guide.

## 0.13.1

- **Faster browsing.** Home, libraries, collections and playlists load faster when several people use the server at once. Importing a large TV guide holds up other saves for less time.
- **Sign-in and sign-out.** Mako now limits repeated sign-in attempts more reliably behind proxies and over IPv6. Signing out or removing an account stops its streams and downloads and removes the affected viewers from SyncPlay. Devices that have been inactive for 400 days need to sign in again.
- **Library privacy.** Fixed gaps in age and library restrictions for images, downloads, playlists, requests, recordings and Jellyfin clients. Only administrators can see full library paths in Jellyfin.
- **Desktop updates.** Linux checks the downloaded package again just before installing it. Windows handles file names from the server more safely. On Wayland, video returns when you restore the window.
- **Playback.** Switching subtitles or quality quickly no longer leaves the previous subtitles on screen. Try again keeps your place.
- **Web.** Fixed the oversized poster on the Activity page and a brief glimpse of the previous account’s pages after switching users.
- **Roku.** Fixed a crash when changing audio as a video ends, stopped playback on sign-out and hid recording controls for viewers without recording permission.
- **Android.** Playback progress resumes syncing after a server outage. Repeated presses on the remote now add up when seeking through music.
- Update the server for the performance and access control fixes. Update your apps for the playback, sign-out and desktop fixes.

## 0.13.0

- **Watch together across Mako and Jellyfin.** Open Watch together in the player and choose Start SyncPlay. Other viewers can join from Home in Mako or the SyncPlay menu in compatible Jellyfin apps. Anyone in the group can pause, play or seek. Mako apps can still watch together with the Jellyfin bridge turned off.
- **Live TV and finished recordings** now work with Watch together on web, desktop, mobile and TV, including Roku. Late joiners see the same moment in the broadcast, even when the group is paused. How far you can rewind depends on the server’s live buffer.
- **Quick Connect for Jellyfin.** Enter the six digits from a Jellyfin app in Mako’s Sign in a TV screen to sign in without typing your password on the TV.
- **Remote control between Jellyfin apps.** Choose a compatible player signed in to your Mako account to control its playback.
- **Updated Jellyfin compatibility.** The bridge now reports version 12.4.0 and improves browsing, playback, guide listings and recording support for newer clients.
- **Update the server and your Mako apps** for the new features. If you use a reverse proxy, allow WebSocket connections to the Jellyfin socket. Groups that include music tracks require Jellyfin clients.

## 0.12.0

- **A home page that knows what you like.** "Top picks for you" and "Because you watched" come from what you watched, saved and rated, and there are rows for highly rated titles, for short films and for things worth seeing again. "More like this" on every movie and show now goes by the people who made it, the actors and the subject, not only the genre. All of it is worked out on your own server.
- **Thumbs up and down** on every movie and show, in all apps. They only change what you are offered, and nobody else sees them.
- **Coming up:** the next episodes of your shows and the next films in your collections, with the day, as a row on Home and a page of its own. The page of a show says when the next episode comes, or that the show has ended.
- **On TV:** the page of a movie or show lists when it is on your channels next, to watch, record or be reminded.
- **Reminders for live TV.** "Remind me" in the guide tells you a minute before a program begins, on every app you have open, with one press to go there. When the program moves to a later time, the reminder moves with it.
- **Live TV goes on in the corner** while you look around in the browser, and comes back large with a click. It can be turned off under Settings, Watching.
- **Multiview:** up to four channels at once in the browser, all the same size or one large, with the sound of the one you click.
- **"Are you still watching?"** After three episodes in a row and an hour and a half without anybody touching anything, Mako asks before it plays the next one. It can be turned off on each device.
- **The episode list is in the player,** in all apps, with every season, so changing episodes no longer means going back.
- **A page for each genre** in your library, from the genre rows on Home and, in the browser, from Browse. Not on Roku yet.
- **Fill the screen** without black bars, in the playback options of the web, desktop, Android and TV browser apps (Z in the browser). On a phone, pull two fingers apart.
- **Tap twice on the left or right of the picture** on a phone to go back or forward 10 seconds, and keep tapping to go further.
- For everything above except the last two, the server has to be updated too.
- **New cards for games on the On now page.** Each team has its own half in its own color, with a large logo that was drawn for that color, and the clock or the start time in the corner. The teams, the score and the channel are below. When both teams wear the same color, the guests change, as they would on the field. In the browser, on phones, computers and TVs. The colors and logos come from the server, so update it too.
- **Fixed: on Linux, the blurred artwork behind a page could be missing in places,** with hard edges around the text. The web and desktop apps now blur the artwork once instead of every time a part of the page is drawn, which is also easier on the graphics card.
- **Live TV goes on with a backup when a channel is down.** Providers take channels away for minutes at a time. If your playlist comes from Dispatcharr with direct links, Mako can now use the other streams a channel has there: a channel that does not answer opens from the next one, usually without a delay you notice, and one that dies halfway starts again from a backup. Turn it on under Settings, Live TV, "Use backups", with an API key from Dispatcharr.
- **A clearer message when a channel is down.** "This channel is no longer at its address" sounded as if it was gone for good. The server's log now says which channels failed and why.
- **Libraries with movies and TV shows together.** Choose "Movies and shows" when you add a library, and one folder can hold both. Mako tells them apart by their names and folders. In Browse, all apps show everything or only the movies or the shows. A library of movies or of shows can become a mixed one under Edit, and recordings can go there too. The server has to be updated. Apps from before this show the two kinds separately.
- **Fixed: on Roku, a movie's poster could show a number left over from a show** after a list changed.
- **Fixed: the Android app could close by itself when you pressed "Try again"** after a channel or a video did not start, on TVs and phones.
- **Fixed: trailers from YouTube did not play in the browser.** The window opened and said "This content is blocked", because the server's own security rules did not allow YouTube. Update the server to get this.
- **Fixed: links to other sites did nothing in the desktop app,** such as "Trailer". They open in your browser again.

## 0.11.0

- **Jellyfin compatibility bridge.** Turn it on under Settings, General to connect Jellyfin clients and third-party apps such as Infuse, Swiftfin, Findroid, Finamp, and Symfonium using your Mako account. Serves on the standard Jellyfin port (8096, with local network discovery) or at `/jellyfin` on Mako's own port, with support for movies, shows, music with lyrics, playlists, live TV, progress sync, direct play, and transcoding.
- **Mako for Samsung and LG TVs, and any TV with a web browser.** They get the same screens as Android TV: home, movies and shows, music with lyrics, live TV with the guide, On now, recordings, search and your colors. There are small apps for Samsung and LG TVs from 2022 on, which find your server by themselves. On other TVs, open `http://<your server>:8470/tv` in the browser. The screens come from your server, so they are up to date whenever it is. This is new and has not been used on a real Samsung or LG TV yet. The README says how to put the apps on.
- **Faster stream startup across libraries and Live TV.** Direct play skips unnecessary MP4 scanning, startup metadata and subtitles load in parallel, live playlists respond immediately as segments finish, and opening HLS segments and tuner probing are tuned to start streams under two seconds while keeping smooth playback buffers.
- **4K HDR, 4K60, and Dolby Vision optimizations.** Added a Vulkan (`libplacebo`) GPU decoding, tone-mapping, and encoding pipeline for 4K60 HDR and Dolby Vision with automatic fallback to VAAPI and CPU-only encoding. Preserved Dolby Vision Profile 5 and 8.1 configuration records during compatible remuxing, removed leftover HDR metadata from SDR conversions, and optimized VAAPI and software fallback—including automatic 30/25 fps Auto fallback under heavy CPU load with adaptive buffering.
- **Signing in on Roku asks once whether to fill in the email address of your Roku account.** Roku's store requires this question. Say no, and you type your name as before. The address only goes to your own server.

## 0.10.2

- **The Roku app is ready for Roku's store.** It passes Roku's own check without a remark, gives memory back when the TV runs low, and has a new tile. With "Autoplay" off in the Roku's settings, Live TV waits until you press OK on a channel. There is now a [privacy page](https://makoserver.org/privacy) and [help](https://makoserver.org/support).
- **Fixed: on Roku, going back quickly from a movie could leave the next page in that movie's color.**
- **Faster on Android TV.** The border around what you selected now moves together with the screen, most of all in the guide, where it used to trail behind the rows. The guide does about a third of the work for each press, so holding a button goes through the channels without stalling.
- **Fixed: going up in a long library on Android TV.** Up did nothing, or jumped to the top of the page.
- **All apps are lighter.** Long libraries and music lists only draw what is on the screen, and watching something takes less of the processor. The desktop app gives memory back after you stop watching. The Android app is less than half the size.
- **Fixed: the Android app could close by itself when an answer from the server was cut off.**

## 0.10.1

- **Live TV has one row of pages on top, everywhere.** Guide, On now, Schedule, Series and Recordings are now in the same place on every one of those pages, in all apps. On now and Schedule used to come after the last channel group, which was a long way with many groups. With a TV remote, the row is one press up from the groups, and Back returns to the guide.
- **Fixed: corners looked different on many Roku TVs.** Rokus that draw their screen in 720p, which includes many 1080p TVs, made every corner half again as round as it should be, so small buttons and logos came out misshapen. All four choices under Appearance, Corners now look the same there as in the other apps.
- **Fixed: with square corners, the show you had selected in the Roku guide was a blank white box.**
- **More of the small things match between the apps:** the corners of game cards, lists and stream details, the picture above the guide on a TV, and the profile pictures on "Who is watching?" on Roku.

## 0.10.0

- **On now, a new page in Live TV.** It starts with the games: every game on your channels with both teams, the score, the clock and where to watch it, and what is coming up in the next day. Below that are the movies, shows, kids' programs, documentaries, news and music that are on right now, with their artwork and how long they still take. Sports has a section for each league, from the NFL, NBA, NHL, MLB and college to soccer. A game on several channels is listed once, and you pick the channel. Open it from the guide, in all apps.
- **Follow your teams.** Choose them on the On now page, and their games come first, up to a week ahead. Everyone has their own teams. An upcoming game can be recorded right from its card.
- **Scores and team logos come from ESPN.** Mako only asks for whole leagues, never for the teams you follow or what you watch. You can turn this off under Settings, Live TV, and the page then lists the games from your guide alone.
- **Signal strength for antenna channels.** With an HDHomeRun, the live bar shows how well the antenna gets a channel, as four bars and a word. When it is too weak, Mako says so once, so nobody looks for the trouble in the server or the network. Stream details have the numbers. In all apps, and also for channels that come through Dispatcharr or another playlist, as long as it passes on the tuner's own addresses.
- **See every antenna channel at once** under Settings, Live TV, with the weakest first. "Measure now" visits every station for a few seconds, which helps when you move the antenna. It never takes the last free tuner.
- **Clearer messages from an HDHomeRun** when a channel does not start: the signal is too weak, every tuner is in use, or the channel is gone.
- **Fixed: a broken ring in the Roku guide.** The ring around the logo of the channel you are watching has whole, round corners again.

## 0.9.1

- **Live TV takes on the color of what you are watching,** like the pages of movies and shows do. The guide, the bars and the page around the player lean towards the artwork of the show, and change with the channel or when the next show starts. The color comes from your library, from the place Mako looks up artwork, or from the picture in the guide. It follows the setting "Pages take on the color of their artwork".
- **The desktop app has a title bar of its own.** Instead of the system's bar on top, Mako's own bar moves the window, and the buttons to minimize, maximize and close sit at its end. They take on the color of the page, and during a video they come and go with the controls. Double-click the bar to maximize. On Linux the window has round corners and a shadow, the buttons are the ones your desktop uses, on the side it has them, and a right click opens the window's menu.
- **Fixed: Discover did not always know what is in your library.** Shows that were recognised with TVmaze could be missed, so a complete show said that Sonarr is looking for it. They are now matched by their numbers at TMDB and TheTVDB instead of their name, and seasons are counted over all your libraries. The page says which seasons are here, and one that is only partly here says how many episodes there are. In all apps.
- **Smoother video on Linux.** On Wayland, the desktop app shows video on a layer of its own under the page, so the page is not drawn again for every picture.

## 0.9.0

- **Live TV has pictures on the bar.** Going back in a channel shows a little picture of every spot, with the show and the time, like movies have. The server makes them while somebody watches, and only for what can still be rewound to. They follow the setting for preview pictures.
- **On a TV, the arrows on the live bar only look around.** The channel waits while you look, OK plays from there, and Back returns to where you were, or to live. Rewind and fast forward do the same in bigger steps, holding a button goes faster, and at the right end is live. With nothing on the screen, one press still jumps right away. Android TV and Roku.
- **Smoother dragging on phones.** The last picture stays until the next one is there.
- **Fixed:** on Android TV, Back after the rewind button returned to a few seconds before where you were. On Roku, the loading ring could stay after a jump.

## 0.8.0

- **Ask for music.** Connect Lidarr under Settings, Requests, next to Radarr and Sonarr. Discover then has music too: popular and new albums, artists, genres, and new albums from artists you already have. An album is one press on Request. For an artist you choose which albums, with singles, EPs, live albums and compilations in their own groups. In the web and desktop apps, on Android, Android TV and Roku.
- **Music works like movies and shows** from there: who may ask and how many per week, approval by the owner, the download as a percentage, and a notice when it is ready to play. Nothing but Lidarr is needed, no other key.
- **The search finds albums and artists that are not here,** and an artist in your library has "More albums" for the rest of what they made.
- **Discover shows only what can be asked for.** With more than one of movies, TV shows and music connected, you choose between them at the top.

## 0.7.0

- **Fewer tabs.** Movies, TV shows and Music moved into one Browse tab, in every app. Each has a tile with its newest posters or covers, and My list and Playlists are there too. On a phone, four tabs have room again.
- **Keep libraries separate,** if you want to. Libraries of one kind are shown together unless you switch this on. Then every library has its own tile in Browse, and movie and TV libraries get their own rows on Home. It is under Appearance in the web and desktop apps, in your account on phones and TVs, and at the bottom of Browse when you have more than one library of a kind. Everybody chooses for themselves, and it is the same on all their devices.
- **Roku:** when a channel failed in full screen, the message no longer stays on top of the guide after you press Back.

## 0.6.1

- **Music.** Add a library of the kind Music under Settings, Libraries, and every app gets a Music tab: web, desktop, Android phones and tablets, Android TV and Roku. Browse albums, artists, songs, playlists and genres, sort and filter them, and find them in the search. Home shows what you heard lately and what is new.
- **A player for it.** Songs go on while you look around the app. What is next can be moved, removed and added to, with shuffle, repeat, a sleep timer and a choice of quality. When the queue ends, music like it can go on. On a phone it plays with the screen off, with buttons on the lock screen; on a computer the media keys work.
- **Lyrics** that move along with the song, from a file next to it, from the song itself, or from LRCLIB.
- **Songs you like, Most played, Played recently,** mixes made from what you play, and music playlists that can be shared with the family.
- **The same loudness for all songs,** if you want it, in the web, desktop and Android apps.
- **Covers, artist pictures and texts** are found without any setup. Mako reads what the files say about themselves and never changes them.
- **An album that is there twice,** say as MP3 and as FLAC, shows each song once and plays the better one.

0.6.0 was never published. It had the same music, but opening lyrics on a Roku stopped the app.

## 0.5.5

- **Movies and episodes play on Roku again.** With 0.5.4 the picture stayed black, the sound went on, and no button on the remote did anything. If you installed 0.5.4 on a Roku, replace it with this version.

## 0.5.4

- **On a TV, the arrows on the position bar only look around.** The video waits while pictures show where you are going, OK plays from there, and Back returns to where you were. Fast forward and rewind do the same in bigger steps, and holding a button goes faster. With nothing on the screen, one press still jumps right away. Android TV and Roku.
- **The pictures match what plays.** They were about 5 seconds late, and up to 10 at worst. This is fixed in every app, for the pictures that are already made too. On a TV each step goes to the next picture, with its time.

## 0.5.3

- **The news has dates.** Episodes that no database lists, like last night's news, now show the day they were on, and go by it when they have no name: "Sunday, Dec 27". Mako takes the day from its own recording, or from the file of another recorder.
- **News and talk shows list the latest episode first,** and Play starts that one. In Continue watching, the newest one waits until you watched it.
- **"Today" and "Yesterday"** beside an episode that was just on, on every screen.
- News and talk shows that a guide names after their host ("... With Tom Example") get their artwork and details.
- A series keeps recording into its own folder, also after its title changed.
- **Find commercials in a whole library,** for shows and movies that another recorder made. Switch it on per library under Settings, Libraries, Edit. Mako looks through each file once, in the background, and leaves the files alone.
- Downloads offer to skip commercials too.
- **Skip commercials, Skip intro and Skip credits work with the mouse** in the web and desktop apps. An invisible part of the controls lay over the button and took the click.

## 0.5.2

- **Checkboxes, switches and menus look like the rest of Mako** in the web and desktop apps. Checkboxes got a slim tick and a clear outline when they are off, and "All seasons" shows a dash when only some are chosen.
- **Drop-down lists are Mako's own** instead of the browser's, also for the day in the guide. They work with the arrow keys, by typing the first letter, and Escape closes only the list.
- **Jump to a letter** in long libraries, with A to Z at the right side.
- **Genres and tabs** show arrows where there is more to the side, and the chosen one is always in view.
- **Mark a movie as watched** right on its page. A watched episode and an unwatched one can now be told apart at a glance.
- **Recordings that did not work** have their own short list below the ones you can watch, and can be cleared together.
- Long dialogs keep their title and buttons in view.
- On phones, the list of recordings has room for its titles, and the buttons above a library stand the same way everywhere.
- The button for full screen changes when it is on, and very short shows in the guide no longer show cut-off letters.

## 0.5.1

Update the server first, then the apps.

- **Live TV on Roku no longer repeats itself** when a channel arrives in bursts or pauses for a few seconds. A Roku that ran out of picture went back about 18 seconds. It now waits and goes on where it stopped.
- **The Android app follows you out of the house.** When a phone changes between Wi-Fi and cellular, Mako finds the server's other address at once and the movie or channel plays on. Without any connection it waits, and goes on by itself from the same place.
- **Downloads wait for Wi-Fi.** On cellular they pause, and carry on from there later.
- At home, the Android app no longer starts on the address for outside when both answer.
- "Try again" above the guide on a phone works. A tap on it opened full screen instead.

## 0.5.0

Update the server first, then the apps. The new parts show up in an app once the server has them.

- **Playlists.** Put movies and episodes together in any order, play them one after the other or shuffled, and share them with the family. Whole seasons and shows can go in at once.
- **Shuffle a show,** and Surprise me for a movie you have not thought of.
- **Trailers and extras.** Extras next to a movie or show ("Featurettes", "Behind the Scenes", `-trailer` and so on) are found and play in Mako. With a TMDB key, trailers from YouTube are offered too.
- **Actors and directors have a page** with everything of theirs in your library.
- **Downloads.** Take the original with you, or a smaller copy that the server makes. The Android app keeps them on the phone, plays them without a connection and tells the server later how far you got. The owner decides who may.
- **Subtitles from the internet,** through OpenSubtitles, picked while you watch. Subtitles can also be moved earlier or later, made larger, and given a background.
- **Sleep timer:** after some minutes, or when this ends.
- **Edit details and artwork:** titles, descriptions, genres and age ratings, and another poster, background or logo, also your own picture. What was changed by hand stays when Mako looks again.
- **History:** everything you watched, by day, only for you.
- **Filters** by decade, picture quality and not watched yet, and sorting by length.
- **A menu on every poster:** play, watched, my list, playlists, and take something out of Continue watching.
- **A look all around the web and desktop apps:** pictures come in softly, pages show their shape while they load, menus and dialogs line up, and phones got their own layouts. Press ? for the keyboard shortcuts.
- **On every screen:** playlists, extras, people, history, filters, menus, the sleep timer and subtitles from the internet are in the web, desktop, Android, Android TV and Roku apps. Details and artwork are edited in the web and desktop apps. Trailers from YouTube cannot play on Roku.
- **Faster:** the web app is less than half the size when it opens, and its pages load when they are needed. Long libraries scroll more smoothly.

Fixed:

- A network folder that cannot be read for a moment no longer loses its movies, and with them who watched what.
- A failed search for details no longer wipes the ones a movie already has.
- A recording that never got its programme says so, instead of keeping whatever came after it. When the disk is full, what was recorded until then is kept.
- Changing how long a recording goes on after the end works while it is recording. Pressing Record on somebody else's recording leaves theirs alone.
- Switching channels works on providers that allow one connection.
- Someone who is signed out, removed or may no longer open a library stops playing at once, and never sees stills from what they may not open.
- Guessing passwords is slowed down even when many guesses come at the same time.
- Live TV, Movies and My list no longer end in an empty page after a network problem.
- Desktop: a stream that stops is opened again by itself.
- Watch together keeps in step after a phone was locked during a jump.
- Guides packed as .gz can be uploaded.
- Roku: Search, zapping and the Favorites filter no longer crash or get stuck, Specials stay open, and playing is lighter on slow TVs.

## 0.4.1

Only the Roku app changed.

- **Roku: the ring around a face** on "Who is watching?" is a circle.
- **Roku TVs with 720p menus:** posters no longer have a thin bright line beside their rounded corners.

## 0.4.0

Update the server first, then the apps.

- **The guide says what is new, live or a premiere,** in every app. Repeats stay as they are. Live and Premiere need the new server, which fetches the guide again when it first starts.
- **Desktop: news and weather shows in the guide** can be read again while they play, and line up with the rest. In 0.3.2 their titles were white on white.
- **Android and Roku: the red line for now** in the guide no longer hides letters, and the red clock no longer covers half of another time. On Android TV the ring around the channel you watch is whole.
- **Web and desktop: a tidier guide.** Every title starts at the same distance from the edge, the red line for now is softer behind the text, the red clock no longer covers half of another time, and the ring around the channel you watch is whole.
- **Web and desktop: with the tall guide,** a channel that does not work says so without covering the buttons of the small player.

## 0.3.2

- **Desktop and Android: updates from inside the app.** Mako says when there is a new version and what is new in it, and one button downloads and installs it. It never does anything during a video, and it can be turned off. On Linux and Android the system asks before it installs. This version still has to be installed by hand; the ones after it do not.
- **Android: the glow behind Home** fades out smoothly instead of ending in a hard line, moves with the page and keeps to the background color you chose.

## 0.3.1

Playback was tried with about fifty kinds of files and channels in a browser, the desktop app, Android, Android TV and a Roku simulator. Update the server and the apps to get all of this.

- **A channel that falls silent carries on where it stopped.** Before, the last seconds came again and again until the source was back, and after half a minute the app gave up. Now it waits for about a minute and repeats nothing.
- **Fewer waits right after a channel or a video opens.** Players heard too late that there was more to play.
- **TVs that promise 5.1 sound and then stand still** get stereo after a few seconds, and that is remembered. "Always stereo sound" under You turns it on by hand.
- **A picture that stands still is noticed** and started again.
- **Films begin at the beginning on Roku**, also when their keyframes are far apart.
- **More files play right:** AAC with 7.1 sound, fragmented MP4 (skipping works now), Dolby Vision without a normal picture, videos turned on their side, files with a cover picture first, and old recordings with wrong or missing color details.
- **Subtitles drawn into HDR films** are bright enough to read.
- **Fewer picture glitches from AMD graphics cards** with older drivers, like the one in the Docker image.
- **Web: the drawing in a profile picture sits in the middle** on the Activity page.

## 0.3.0

- **Android TV and Roku: Back goes up one step at a time** instead of straight to Home. In the guide it goes to the channel that is playing, then to the categories, then to the tabs, and then to the tab you came from. Movies and TV shows work the same way, and coming back from the schedule or from search puts you where you were.
- **Roku: signing in happens on the TV.** Roku's store no longer allows codes that are entered on a phone or a website, so the code is gone. Pick who is watching and type or speak the password. A wrong password can be corrected instead of typed again, and "Show password" shows what you typed.
- **Roku: a new server can be set up from the TV**, without a browser.
- **Roku: subtitles follow the Roku's caption settings**, looks included. If yours are gone after the update, captions are off on your Roku: choose them once in Mako and they stay.
- **Roku: the * button opens the Roku's own menu** during a video, and Mako's options while its buttons show.
- **Roku: titles can be opened from outside the app**, through deep links.

## 0.2.0

The first release with ready-made apps.

**New**

- **Watch together.** Movies and episodes in sync on browsers, computers, Android, Android TV and Roku. Pausing, jumping and the next episode count for everyone, and the others wait for whoever has to load. Others join from their Home page.
- **Collections.** Films that belong together, in story order, with what is missing and what is not out yet.
- **Pictures while scrubbing** in every app.
- **Your year:** what you watched, by month, time of day, title and genre.
- **Notifications** to Discord, ntfy or a web hook.

**Good to know**

- Update the server first: the apps need one that is at least as new.
- Android: this APK is signed with Mako's own key. If you had an earlier one, remove it first and sign in again. From here on, updates install over each other.
- Windows and macOS warn before the first start, because no company vouches for the app: "More info, Run anyway" on Windows, and System Settings, Privacy & Security, "Open Anyway" on a Mac.
- The Linux app needs mpv, which the packages ask for.
- Watching together was tested in browsers and on an Android phone emulator. The versions for Roku, Android TV and the desktop app are new and less tried.
