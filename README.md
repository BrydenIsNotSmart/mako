# Mako

**[makoserver.org](https://makoserver.org)**: try it in your browser, get the apps, and find help. Questions, ideas, or a setup to show? [Join the Discord](https://discord.gg/mn4CV6hrcq).

A media server for your home: movies, TV shows, music, and live TV with a guide, recordings and rewind, skipping of intros and credits, playlists, downloads for the road, subtitles from the internet, watching together, and requests through Radarr, Sonarr and Lidarr. It runs on your own computer. There is no Mako account and no central service; people sign in to your server.

![The web app on live TV: a rewound channel with the kept part, live and your place marked](docs/live.png)

| | |
| --- | --- |
| ![Home](docs/home.png) | ![Live TV on a TV](docs/tv.png) |
| ![The owner's dashboard: who is watching, channels that are open, and the server's health](docs/dashboard.png) | <img src="docs/remote.png" alt="The phone as the remote of a TV" width="300"> |

The pictures show open films by the [Blender Foundation and Blender Studio](https://studio.blender.org/films/), [CC BY](https://creativecommons.org/licenses/by/4.0/), on made-up channels.

| Part | What it is |
| --- | --- |
| `server/` | Rust server. One program with the web app inside it, one SQLite database |
| `apps/web/` | Web app (React, Vite) |
| `apps/native/` | One app for Android phones, tablets and Android TV (React Native, Expo) |
| `apps/desktop/` | Desktop app for Linux, Windows and macOS: the web app in its own window, with mpv behind it (Tauri) |
| `apps/roku/` | Roku app, with the look of the Android TV app (BrighterScript, SceneGraph) |
| `apps/tv/` | Small apps for Samsung and LG TVs. They find the server and open the Android TV app's screens, which the server hands out as a web page under `/tv` |
| `packages/core/` | Shared by all of them: API, playback rules, live TV timeline, colours, icons |

## Download the apps

The [latest release](https://github.com/BrydenIsNotSmart/mako/releases/latest) has them all. They need a Mako server; [run that first](#run-it).

| For | File |
| --- | --- |
| Android phones, tablets and Android TV | `_android.apk` |
| Roku | `_roku.zip`, put on [as described below](#the-roku-app) |
| LG TVs from 2022 | `_lg.ipk`, put on [as described below](#samsung-lg-and-other-tvs) |
| Samsung TVs from 2022 | `_samsung.wgt`, put on [as described below](#samsung-lg-and-other-tvs) |
| Other TVs with a browser | Nothing to install: open `http://<your server>:8470/tv` |
| Windows | `_x64-setup.exe` |
| macOS, Apple chips | `_aarch64.dmg` |
| Debian and Ubuntu, Fedora, Arch | `.deb`, `.rpm`, `.pkg.tar.zst` |

What changed is in the [changelog](CHANGELOG.md). Keep the server at least as new as the apps.

## Run it

### With Docker

```sh
mkdir mako && cd mako
curl -fO https://makoserver.org/compose.yaml
MEDIA=/path/to/your/media docker compose up -d   # open http://localhost:8470
```

The image is for x86 and ARM computers with 64 bits. In the setup, choose folders under `/media`. Accounts, artwork, recordings and temporary video live in the `mako` volume. To keep `MEDIA` for next time, put it in a file called `.env`. Update with `docker compose pull && docker compose up -d`. To stay on one version, write its number instead of `latest` in `compose.yaml`. In a clone of this repository, `docker compose up -d --build` builds the image from the source.

- **Files that cannot be read:** set `user:` in [compose.yaml](compose.yaml) to the owner of your media.
- **Converting on the graphics card (AMD, Intel):** uncomment the `devices` and `group_add` lines there.
- **Converting on the graphics card (NVIDIA):** install the [container toolkit](https://docs.nvidia.com/datacenter/cloud-native/container-toolkit/latest/install-guide.html), then uncomment `runtime: nvidia` and the two `NVIDIA_` lines. `graphics` in the second one is for HDR: some versions of the toolkit need it to let the card work out the colors.
- **Networking:** the container uses the host's network. Apps find the server that way, and it is how Mako opens the router's port and tells people at home from people away. With a port mapping instead, visitors from outside can look like they are at home, so do not use one together with remote access. That applies to Docker Desktop on Windows and Mac too; run Mako directly there.

### Without Docker

You need [Rust](https://rustup.rs) 1.90, Node 24 with pnpm, and `ffmpeg` with `ffprobe` on the path.

```sh
pnpm install
pnpm build                    # web app and TV app, then the server with both inside
./server/target/release/mako  # open http://localhost:8470
```

The first person to open it from the home network creates the owner account. After that, Settings covers libraries, live TV, family and remote access.

Movies and shows are named the usual way: `Movies/Sintel (2010)/Sintel (2010).mkv`, `Shows/The Bear/Season 1/The Bear S01E03.mkv`. Shows get artwork from TVmaze without any setup. Movie posters and descriptions come from [TMDB](https://www.themoviedb.org/settings/api). Until Mako has a key of its own, that takes a free one, added under Settings or as `MAKO_TMDB_KEY`.

#### As a service

```ini
# /etc/systemd/system/mako.service
[Unit]
After=network-online.target
[Service]
User=mako
Environment=MAKO_DATA=/var/lib/mako
ExecStart=/usr/local/bin/mako
Restart=on-failure
[Install]
WantedBy=multi-user.target
```

| Variable | Default | |
| --- | --- | --- |
| `MAKO_DATA` | `~/.local/share/mako` | Database, artwork, recordings and temporary video. Use a disk with room |
| `MAKO_PORT`, `MAKO_TLS_PORT` | `8470`, `8471` | Home network, and HTTPS for remote access |
| `MAKO_FFMPEG`, `MAKO_FFPROBE` | from the path | |
| `MAKO_COMSKIP` | from the path | Finds commercials in recordings and libraries. The Docker image has it |
| `MAKO_LOG` | `info` | For example `info,mako=debug` |

## Jellyfin apps

In **Settings → General → Jellyfin apps**, turn on **Let Jellyfin apps connect**. Enter the address shown there in the client, then sign in with your Mako username and password. On your home network the default is `http://<server>:8096`. You can also use `http://<server>:8470/jellyfin`. Setting the Jellyfin port to `0` leaves only the second address. For remote access, use Mako’s HTTPS address with `/jellyfin` appended.

The bridge targets the [Jellyfin 12.4 client API](https://repo.jellyfin.org/files/openapi/stable/jellyfin-openapi-12.4.json) and keeps older user-scoped routes. It covers library browsing, movies, shows, music, playlists, direct streaming, HLS playback, watch progress, favorites, ratings, live channels, guide listings and recordings. Device profile matching covers common containers, codecs and bitrate limits. The bridge does not host Jellyfin Web or provide Jellyfin server administration. Use Mako to schedule recordings.

- **Quick Connect** lets you sign in without typing a password on your TV. Enter the six digits shown by the Jellyfin app in Mako’s **Sign in a TV** screen or in Quick Connect on another signed-in Jellyfin client. Codes expire after ten minutes and work once. Only approve a device you recognize.
- **Remote control** works between Jellyfin apps signed in to the same Mako account. Keep the receiving app open and choose it from the controller’s device list. The receiving app must advertise media control support.
- **SyncPlay** lets people on the same server create or join a group in compatible Jellyfin apps. Everyone in the group needs access to the whole queue. Queues support up to 500 movies, episodes, music tracks, live channels or completed recordings. Groups disappear when the last player leaves or Mako restarts.

For **live TV**, start a channel in a Jellyfin app that supports SyncPlay for live streams, then create a group. You can also pick a channel in an existing group. Everyone needs Live TV access. Late joiners start at the group’s broadcast time, even when the group is paused. Seeking depends on the player and Mako’s rolling buffer. If a pause outlasts the buffer, playback resumes at the oldest available point.

If you use a reverse proxy, forward WebSocket upgrades for remote control and SyncPlay at `/jellyfin/socket` on the main server or `/socket` on the dedicated Jellyfin port.

If an app still reports an old version after updating and restarting Mako, open `/System/Info/Public` under the same server address the app uses. Check that `Version` is `12.4.0` and that the server name is yours. If those match, refresh the app’s saved server connection.

## Live TV

Settings, Live TV takes an M3U playlist (address or file), an Xtream login, or an HDHomeRun tuner. XMLTV guides named in a playlist are found by themselves; others can be added.

**One connection per channel.** The first viewer opens the channel. The server writes it to a rolling buffer on disk, and everything else reads that buffer: other viewers, lower qualities, people who rewound, and recordings. Ten people on one channel use one connection to the provider or one tuner.

**Rewind.** Pause, go back, start the programme over or jump to live. The bar shows what is kept, where live is and where you are. The buffer starts when the channel is opened and holds 90 minutes unless you change it. It shrinks when the disk has less than 2 GB left. A channel nobody watches is closed after a minute.

**On now.** Next to the guide is a page with what is on: games by league with both teams, the score and the channels that have them, then movies, shows and other kinds. Everybody can follow teams, whose games then come first, up to a week ahead. The games come from your guide. Scores and team logos come from ESPN's public scoreboard, which is asked for whole leagues only. The owner can turn that off under Settings, Live TV.

**Reminders.** "Remind me" on a program in the guide, or on the page of a movie or show that is on soon, tells you a minute before it begins, on whatever app you have open.

**Several at once.** In the browser, live TV goes on in the corner while you look around, and Multiview shows up to four channels side by side with the sound of one. Each channel counts towards what your provider or tuner allows. The desktop and TV apps show one channel at a time.

**Limits.** Xtream and HDHomeRun say how many channels can be open at once, and playlists can be given a number by hand. When all are in use, Mako says which channels are on so you can join one.

## Recording

Press Record on anything in the guide and choose this one or the series. The Schedule, next to the guide in every app, shows what will be recorded, what is on now, the series and what is finished.

- **Into a library.** Recordings can go straight into a TV or movie library, named the way Mako and other players expect, or into a folder of their own. The default for shows and for movies is under Settings, Live TV, and every series can have its own. Mako has to be allowed to write there: with Docker, mount that folder without `:ro` (see `compose.yaml`).
- **Series:** only new episodes or repeats too, one channel or any, how many minutes early and late, and how many to keep. Episodes that are already in your library or were recorded before are left out.
- **When too much is on at once,** the order of the series decides. Something that does not fit is recorded at a later showing if there is one, and the schedule says what will probably be missed and why.
- **Commercials** are looked for after recording with [Comskip](https://github.com/erikkaashoek/Comskip), if you switch that on. Nothing is cut: the breaks are saved in an `.edl` file next to the video, and players offer to skip them. It is a guess, and sometimes off by an advert. A library with recordings from somewhere else can be looked through too: switch on "Find commercials" when you edit it under Settings, Libraries. Those breaks are kept in Mako's database, so the folder can be read only.

A recording of a programme that is already on includes the part that is still in the buffer. One that is interrupted, by an outage or a restart of the server, goes on where it can and is joined at the end.

## Skipping intros and credits

Mako looks at every movie and episode once, in the background, and players then show Skip intro, Skip credits or, in recordings and libraries that are looked through for them, Skip commercials. Each person can also have any of them skipped without asking, per device. The next episode is offered when the credits begin.

- **Intros** are found by listening for the music that the episodes of a season share, so it takes at least two episodes. A show that only has a title card has nothing to skip.
- **Credits** are found by looking for names on a plain background, and in shows also by the music. Credits drawn over pictures are missed. A scene after the credits is left alone.
- **Chapters** in the file that are named intro or credits are used instead of guessing.

Files are not changed. It pauses while the server is converting video for someone. Progress and the switch are under Settings, Playback, and "Find intros and credits again" is in the menu of a title.

## Pictures while scrubbing

Moving along the timeline shows a picture of where you would land, in the web and desktop apps, on Android and Android TV, and on Roku. Mako makes them once per file in the background: one small picture every 5 to 20 seconds, depending on length, taken from keyframes only, so even 4K files go quickly. It waits while the server converts video for someone. A two-hour movie takes about 5 MB, kept under `previews` in Mako's data folder as one BIF file. Nothing is made while that disk has less than 10 GB free. Browsers fetch that file in one go the first time you point at the bar, so scrubbing never waits for a picture. The switch and the progress are under Settings, Playback.

Live channels have them too, for everything that can be rewound to. Those are made as the channel goes by, one every 10 seconds while somebody watches, and are kept in memory only.

## Watching together

Start a movie, episode, live channel or finished recording. Open **Watch together** and choose **Start SyncPlay**. Look for the people button on web and desktop, or open **Options** on phones, tablets and TVs, including Roku.

Other viewers on the same server can choose **Join** on Home. On the web, you can also copy a link from the player. Everyone needs access to every item in the group’s queue, including Live TV access for channels and recordings.

- Anyone can pause, play, seek or choose another episode for the group. Each viewer keeps their own quality, audio and subtitle settings.
- After a jump or a stall, the group waits up to 20 seconds for players to catch up. Players correct drift by adjusting speed or seeking.
- Live TV uses the same broadcast time for everyone. Seeking is limited to the channel’s rolling buffer. If a pause outlasts the buffer, playback resumes at the oldest available point.
- Choose **Carry on alone** to leave. The group ends when the last player leaves or the server restarts.

Mako apps can watch together with the Jellyfin bridge switched off. With the bridge enabled, compatible Jellyfin clients can join from their SyncPlay menu, and Mako viewers can join Jellyfin video groups from Home. Queues containing music require Jellyfin clients.

## Playlists and shuffle

The menu on any poster, episode or season has "Add to a playlist". A playlist holds movies and episodes in any order, up to whole shows, and plays one after the other or shuffled. It is yours alone until you share it with the family; they can then play it, and everyone still only sees what they may open. Shows can be shuffled without a playlist.

## Picks and what is coming

The home page has rows that are about you: top picks, titles like the ones you watched, and things worth seeing again. They come from what you watched, saved and gave a thumb up or down. Your server works this out by itself from the genres, people and years of what is in the library, and tells nobody.

Coming up lists the next episodes of the shows in your library and the next films in your collections. The dates come from TMDB or TVmaze, whichever recognized the show.

## Libraries

All libraries are in the Browse tab. Several of one kind are shown together: two movie libraries are one tile called Movies. Whoever would rather have them apart switches on Keep libraries separate, under Appearance or on the Browse page. It counts for that person, on all their devices.

A library has movies, TV shows, music, or movies and shows together. For the last one, choose Movies and shows when you add it and give it the folder that holds both. Mako goes by the names: a file with a season and an episode, like `Fargo S01E02`, or one in a season folder is part of a show, and everything else is a movie. Folders that only sort, like `Movies` and `TV`, may be in between, or not. Numbers alone can mean either, so `Rocky - 2` and `Rocky - 3` side by side are taken for episodes. The year in the name settles that: `Rocky II (1979)`. A mixed library has its own tile in Browse, where you see everything or only the movies or the shows, and what is in it also counts under Movies and TV shows. A library of movies or of shows can be made a mixed one later, under Edit, and keeps what people have watched.

## Music

Add a library of the kind Music and choose its folder. The usual layout is `Music/Artist/Album/01 Song.flac`, but Mako goes by what the files say about themselves first, and by folders and names where they say nothing. It reads MP3, FLAC, AAC, Apple Lossless, Ogg, Opus, WAV, AIFF, WMA and more, and never changes a file. An album that is there twice shows each song once, from the better file.

- **Original first.** A device gets the file as it is when it can play it, and MP3 made on the server when it cannot, or when somebody chooses a lower quality to save data.
- **Covers** come from the folder or the file. What is missing, and pictures of artists, comes from Deezer, and texts about artists from MusicBrainz and Wikipedia. For that, Mako sends them names of artists and albums.
- **Lyrics** come from an `.lrc` or `.txt` file next to the song or from the song itself, or else from LRCLIB, which gets the artist, title, album and length.
- **Mixes and what comes next** are worked out on your server from what is in the library and what was played there.

## Trailers and extras

Extras are found next to a movie or show, in folders like `Featurettes`, `Behind The Scenes`, `Trailers` or `Extras`, or by the end of the name: `-trailer`, `-featurette`, `-deleted` and so on. They have their own row on the title's page. With a TMDB key, trailers from YouTube are offered as well.

## Downloads

Download, in the menu of a movie or episode, takes the original or a smaller MP4 that the server makes first. In a browser the file is saved like any other. The Android app keeps downloads itself, plays them without a connection, and tells the server later how far you got. Who may download is set per person under Family.

## Subtitles from the internet

With a free key from [OpenSubtitles](https://www.opensubtitles.com), set under Settings, Playback, everyone can look for subtitles in their language from the player. They are kept on the server and never written next to your files. In the player, subtitles can also be moved earlier or later, made larger and given a background.

## Changing details and artwork

The owner can change titles, descriptions, genres, age ratings, posters, backgrounds and logos from the menu of a title, and choose the right movie or show when Mako took it for another. What was changed stays when Mako looks for details again, and can be put back field by field.

## Collections

Films that belong together, like the parts of a series, are gathered by themselves: from TMDB, or from the `<set>` in NFO files. A collection shows every part in story order, including the ones that are not on the server yet and those that are not out. With requests set up, the missing ones are one tap away, or all of them at once. The page of a film shows the rest of its collection, and the home page has "Next in your collections": the next film after the last one you watched. Movies, Collections lists them all. Age limits apply, and films that are not on the server stay hidden from people with an age limit.

## Your year

Everybody has their own page of what they watched, for any year, under Your year in the account menu: hours, movies, episodes and channels, favourite shows, films, channels and genres, month by month and by time of day, the biggest day, the longest run of episodes in a day, the longest run of days, against the year before, and one word for how you watch. Live TV and recordings count too. It is worked out on your server from what you played there, and only you see yours.

## Notifications

The server can send messages to Discord, to phones through [ntfy](https://ntfy.sh), or to any web hook (JSON with event, title, body, image and link), under Settings, Notifications. Choose per place: what is new on the server, requests (somebody asks, it is ready), finished recordings, and problems (failed recordings, stuck requests, a nearly full disk). New files are told once a copy has been quiet for three minutes, so a season that arrives file by file is one message: "The Bear: 10 new episodes (S3 E1 to E10)". "Send a test" checks the address. With an address for away from home set, messages link to the server.

## Stream details in the player

Every app can show the technical side of what is playing, over the picture: Options, Stream details (or the I key in a browser). It lists the source and what the server sends, the decoder, frames dropped, seconds ready to play, times it had to wait, and for a channel how it comes in. What a device does not report is left out: a Roku does not name its decoder, and older ones do not count dropped frames.

## Discover and requests

Discover shows movies, TV shows and music that are not on the server yet, in the web app and on Android, Android TV and Roku. Search finds them too, under what you already have. Pressing Request passes a movie to [Radarr](https://radarr.video), a show, by season, to [Sonarr](https://sonarr.tv), and an album, or the ones you choose from an artist, to [Lidarr](https://lidarr.audio). Mako follows it from there: waiting for approval, looking, downloading with a percentage, ready to watch or play.

Connect them under Settings, Requests, with their address and API key (in each of them: Settings, General). One is enough: Discover shows what can be asked for. Mako looks for them on the server's own computer first. Then choose the quality and the folder.

- **Who may ask** is set per person under Family: not at all, after the owner approves, or straight away. A number of requests per week can be set for everybody except owners. Age limits apply to Discover as well.
- **Folders:** Radarr, Sonarr and Lidarr have to save where a Mako library looks. New files are then picked up by themselves.
- **More to browse:** without a TMDB key, Discover shows what Radarr, Sonarr and TVmaze offer. With one it adds trending titles, genres, new releases and what is coming soon.
- **Music** needs no key: popular and new albums, genres and artists come from Deezer, MusicBrainz and ListenBrainz. Discover also shows new albums from artists you already have. Singles, EPs, live albums and compilations can be asked for as well.

Mako only passes requests on. Where Radarr, Sonarr and Lidarr look, and what they may download, is up to how you set them up.

## The phone as the remote

Every person can control the TVs that are signed in with their account, from the Android app: the remote icon at the top. Play, pause, stop, jump, change channel, subtitles and sound, an arrow pad, and typing into the TV's search. "Play on TV" on a movie or an episode starts it there. Volume works on Android TV; a Roku does not let apps change it.

It goes through the server, so nothing has to be paired and the phone does not need to be on the same Wi-Fi. The TV has to have Mako open. At home, the family can also use each other's TVs. The owner can turn that off under Settings, General. People with an age limit only ever see their own.

## Making it your own

Everybody can change how Mako looks to them, under Appearance in the account menu of every app: the color, a deeper, softer or fully black background, how round the corners are, the color of buttons and of what is selected, and the color of the water in the logo. The guide can be colored by kind of program (movies, series, news, sports, kids, music, factual); that is off at first. It belongs to the account, so it is the same on all of somebody's devices, and a TV that is on changes right away.

Under Profile picture there are drawings, the letters of your name, or a photo from a phone or computer. The server keeps a small square of the photo and nothing else that was in the file, such as where it was taken. The apps show these pictures before anyone has signed in, when choosing who is watching.

## For the owner

Settings opens on a dashboard: who is watching what, on which device, how it is sent and why it is converted, with buttons to pause it, send a message or stop it. Below that are the open channels and the server's network, processor and memory.

- **Stream details:** open any stream on the dashboard to see its codecs, resolution and bit rates, what the server makes of it, how much is ready to play on the device, and every wait, dropped frame or lost connection so far.
- **Activity:** hours watched per day, by person, title, device and hour of the week, and the full history. The quality part shows how often playback had to wait, which titles, channels and devices have trouble, and why videos were converted.
- **Family:** per person: libraries by age, live TV, recording, requests, use away from home, how many streams at once, and pausing an account.
- **Devices:** everything that is signed in, with names you can change and a way to sign it out.
- **Playback:** limits for streams and conversions at the same time.
- **Log, backup and restart** from the browser.
- **Backups:** Mako copies its database every day and before every update. See [Backups](#backups).

The history stays on your server.

## Backups

Once a day Mako writes a copy of its database to `backups` in its data folder and keeps the last three. When a new version starts for the first time, it makes one before changing anything, and keeps those of the last two updates. Settings, Overview lists them, with a button to make one right away and one to download each.

Accounts, settings, libraries, channels, playlists and what everybody watched are in the database. Your videos, music and recordings are not, and neither are pictures, subtitles and certificates; those stay in the data folder. The copies contain password hashes and keys, so keep them to yourself. They are on the same disk as the original: download one now and then, or include the folder in the backup of the computer.

To go back to one:

1. Stop Mako: `docker compose stop mako`.
2. In the data folder, move `mako.db`, `mako.db-wal` and `mako.db-shm` somewhere else. The last two may not be there.
3. Copy the backup to `mako.db`, readable and writable by the user Mako runs as.
4. Start Mako. To undo an update, start the version from before it, with the copy named after that update.

With the `compose.yaml` from here the data folder is the volume `mako`. `docker run --rm -it -v mako_mako:/data debian bash` opens it; `docker volume ls` shows the exact name.

## Away from home

Off until the owner turns it on. Mako then opens port 443 on the router over UPnP and gets a real certificate from Let's Encrypt, for a domain, a free DuckDNS name, or [the bare IP address](https://letsencrypt.org/2026/01/15/6day-and-ip-general-availability.html). Settings shows each step and says what to do if the router refuses. If something else at home already uses port 443, pick another port under Advanced and use a DuckDNS name, or let your existing web server pass visitors on to port 8470 and enter that `https://` address. This cannot work when the internet provider shares one address between customers (CGNAT); Mako detects that. Use a tunnel or VPN there and enter its `https://` address under Settings.

Accounts can only be created with an invite from the owner, only the HTTPS port is opened on the router, and sign-in attempts are limited.

## The Android app

One APK for phones and Android TV. It needs JDK 17 and the Android SDK.

```sh
cd apps/native
pnpm run apk    # android/app/build/outputs/apk/release/app-release.apk
```

Install it with `adb install` or any file manager. On a TV, the app shows a code; enter it in the web app under Settings, Sign in a TV. An APK you build yourself is signed with the debug key; the ones in the releases carry Mako's own. Android does not install one over the other, so remove the app first when you switch.

## The desktop app

The web app in a window of its own, with [mpv](https://mpv.io) for the video. mpv plays files as they are: HEVC, HDR, DTS, TrueHD, 10-bit, interlaced channels, picture subtitles. The server hardly ever has to convert for it. Media keys work, the app remembers the server, and it switches by itself between the address at home and the one away from home.

It needs Rust, Node, pnpm and [what Tauri needs](https://tauri.app/start/prerequisites/):

```sh
cd apps/desktop
pnpm run build    # src-tauri/target/release/bundle
```

- **Linux**: a deb and an rpm. On Arch, `cd arch && makepkg -si` packs the same build. mpv (libmpv2) is required, and so are desktop effects, because the page lies over the video. On Wayland the video has a surface of its own under the window; if that ever looks wrong, start it with `MAKO_VIDEO_INSIDE=1`.
- **Windows**: an installer. Put `libmpv-2.dll` in `src-tauri` first, from the `mpv-dev` download of [these builds](https://github.com/shinchiro/mpv-winbuild-cmake/releases).
- **macOS**: a dmg. It plays with Safari's engine and not with mpv, so the server converts more.

Ready-made ones are in the [releases](https://github.com/BrydenIsNotSmart/mako/releases). No company vouches for them, so Windows and macOS warn before the first start: "More info, Run anyway" on Windows, and System Settings, Privacy & Security, "Open Anyway" on a Mac.

### Updates

The desktop and Android apps ask GitHub for the latest release when they open and once a day. That request says nothing about you or your server. If there is a newer one, they say so, never during a video, and install it when you press Update. You can turn this off under Settings, This app, or under You on Android.

- An app may be newer than its server only in the last number. If the server has to go first, the app tells its owner and offers nothing to anyone else.
- **Desktop:** every release has `SHA256SUMS`, signed with Mako's key, and an app only installs what is on that list. On Linux the package manager installs it (pacman, apt, dnf or zypper) and the system asks for your password. A copy you built yourself and run from its folder only links to the download.
- **Android:** Android checks that an update is signed with the same key, and asks before it installs. The first time, it also wants permission for Mako to install apps.

## The Roku app

The app is not in the Roku store yet ([what it takes](apps/roku/store/listing.md)). Until then it goes on over the network, with the Roku in developer mode:

1. On the Roku remote, press Home three times, Up twice, then Right, Left, Right, Left, Right. Choose a password and let it restart.
2. Open `http://<the Roku's address>` in a browser, sign in as `rokudev` with that password, and upload the `_roku.zip` from the [latest release](https://github.com/BrydenIsNotSmart/mako/releases/latest).

Or build and send it from a computer on the same network:

```sh
cd apps/roku
ROKU_HOST=192.168.1.30 ROKU_PASSWORD=yours pnpm run install:tv
```

A Roku keeps one app installed this way at a time.

Signing in happens on the TV itself: pick who is watching and enter the password, or make the owner's account on a new server. There is no code to type on a phone, because [Roku's rules for its store](https://developer.roku.com/docs/developer-program/certification/certification.md) (2.2) forbid any sign-in away from the TV. The password can be typed, spoken letter by letter into the remote, or typed with the keyboard in Roku's own phone app.

Subtitles follow the Roku's own caption settings: on, off, after an instant replay, or on a TV while it is muted, with its colours and sizes (not its fonts and edge effects). Choosing subtitles in Mako changes that same setting, so it counts for other apps too. With nothing over the picture, the * button opens the Roku's menu; with Mako's buttons showing, it opens Mako's options.

Titles can be opened from outside, by the Roku or by anything on your network, such as a home automation:

```sh
curl -d '' "http://192.168.1.30:8060/launch/dev?contentId=movie-12&mediaType=movie"
```

`contentId` is `movie-12`, `show-5` (with `mediaType=series` it plays the next episode, with `season` it opens the page), `episode-34`, `recording-7` or `channel-<id>` (`mediaType=livefeed`). The number of a movie or show is in its address in the web app. While Mako is open, `input` instead of `launch/dev` does the same without starting it again.

The server has to be at least as new as the app. Roku only plays converted video in MPEG-TS pieces, which older servers do not make.

## Samsung, LG and other TVs

These TVs run the same screens as the Android TV app, as a web page that comes from your server. So they always fit the server, and only the server has to be updated.

**Any TV with a web browser,** such as Hisense, Vizio or Philips, or an Xbox: open `http://<your server>:8470/tv` and bookmark it. The browser has to be about as new as Chrome 85, from 2020.

**LG, webOS 22 and newer.** The app is not in LG's store. It goes on over the network:

1. Make a free account at [webostv.developer.lge.com](https://webostv.developer.lge.com), install the app "Developer Mode" on the TV, sign in and turn it on. LG turns it off again after a while unless you extend the time in that app, and Mako goes with it.
2. On a computer with Node.js, run `npm install -g @webos-tools/cli`, then `ares-setup-device` to add the TV. `ares-novacom --device <name> --getkey` asks for the passphrase the TV shows.
3. Run `ares-install --device <name> Mako_<version>_lg.ipk`.

**Samsung, 2022 and newer.** Samsung TVs only take apps that are signed for that very TV, with a certificate only you can make:

1. On the TV, open Apps, press 1 2 3 4 5, turn on Developer mode, enter the address of your computer and restart the TV.
2. Install [Tizen Studio](https://developer.samsung.com/smarttv/develop/getting-started/setting-up-sdk/installing-tv-sdk.html) with its TV extension, and make a Samsung certificate in its Certificate Manager while the TV is connected.
3. Sign and install: `tizen package -t wgt -s <certificate profile> -- Mako_<version>_samsung.wgt`, then `tizen install -n Mako_<version>_samsung.wgt -t <TV>`.

The app looks for the server on your network, and an address can be typed too. Build both with `pnpm --filter @mako/tv package`.

**Fire TV:** models with Fire OS are Android underneath, so the `_android.apk` should run there. The newest sticks have Vega OS, which cannot run Android apps.

## Working on it

```sh
pnpm dev:server   # needs apps/web/dist once: pnpm --filter @mako/web build
pnpm dev:web      # port 5173, talks to the server on 8470
pnpm --filter @mako/native tv   # the screens for TVs with a browser, which the server has under /tv
pnpm check        # types and tests
```

A release: `node scripts/version.mjs 0.3.0`, write what changed in `CHANGELOG.md`, commit, and push the tag `v0.3.0`. GitHub builds every app, signs the list of downloads with the secret `UPDATE_KEY` and publishes them, and then puts the Docker image on ghcr.io. Only a change of the last number may work with older servers of the same line; if the apps need something new from the server, raise the middle one. Running the workflow "Release" by hand builds them without publishing.

## Not there yet

- iOS: the code is shared, but it has never been built or run.
- Skipping recaps, unless the file has a chapter for them.
- Desktop: used for real on Linux with an AMD graphics card (Wayland and X11). On Windows and macOS only a short automatic test has run: open, play, pause, jump, full screen. The Mac build is for Apple chips.
- Roku: mostly tested in a simulator, and on one TCL Roku TV so far.
- Samsung, LG and other TVs with a browser: tested in the browser versions of those TVs on a computer, and never on a real TV yet. Whether HDR, surround sound and MKV files play depends on the TV; what it cannot play, the server converts.
- Fire TV: never tried.
- Apple TV: most of the code could be used, but building it needs a Mac.
- Photos.
- Music: used on a real Roku TV; the Android apps have only run in emulators so far. No downloads of songs yet, and the remote in the phone app does not control music on a TV. On Roku the loudness cannot be evened out, and music ends when the app closes.
- A download on a phone keeps its own place: it does not know how far you got on another device.
- Teletext and DVB subtitles on live channels.
- NVIDIA, Intel Quick Sync and Apple encoders are chosen automatically if they pass a test clip, but only VAAPI and the processor have been used for real.

## Licence

[AGPL-3.0](LICENSE). The Archivo font is under the [SIL Open Font License](apps/web/public/fonts/OFL.txt).
