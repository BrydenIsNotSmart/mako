# Changelog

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
