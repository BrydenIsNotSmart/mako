# Privacy

Last changed: December 29, 2026

Mako plays movies, shows, music and live TV from a server that you, or somebody you know, runs at home. This page is about the Mako apps, including the one for Roku, and about the Mako server.

**The makers of Mako do not collect anything about you.** There is no Mako account and no Mako cloud. The apps contain no ads, no analytics and no tracking, and send nothing to us.

## The Roku app

- **It only talks to the Mako server you choose.** To find it, the app looks for Mako servers on your home network. Pictures and video come from that server too.
- **What it keeps on the Roku:** the address of your server, a key that keeps you signed in, your name on that server, and your settings. Your password is sent to your server to sign in, and is not kept on the Roku. Signing out removes the key, and removing the app removes everything.
- **What it sends to your server:** the name you gave your Roku and what video it can play, what you watch and how far you got, and what you choose, such as favorites and settings. Your server uses this to continue where you stopped and to pick the right video.
- **Voice:** Roku itself turns what you say into text. Mako receives only the text.

The other Mako apps work the same way. The ones for computers and Android phones also ask GitHub whether there is a new version.

## Your Mako server

Everything the server knows is on the computer it runs on: accounts, history, settings and the library. Whoever runs that server can see what the people on it watched, and can remove accounts with everything that belongs to them. If the server is not yours, ask that person about your data.

To find artwork, descriptions and lyrics, the server asks outside services for the titles in the library. Depending on what is there and switched on, these are The Movie Database, TVmaze, TheTVDB, fanart.tv, MusicBrainz, the Cover Art Archive, Lidarr, Deezer, Wikipedia, Wikidata, LRCLIB, OpenSubtitles, YouTube (trailers) and ESPN (scores, always for whole leagues). They see the internet address of the server and the title, never who is watching. OpenSubtitles also gets a fingerprint of the file, to find subtitles that fit. If the owner connects Radarr, Sonarr, Lidarr or a TV provider, the server talks to those too.

## Children

Mako is not made for children under 13 in particular, and we do not collect data about anybody, children included.

## Changes and questions

A change to this page shows in [its history](https://github.com/BrydenIsNotSmart/mako/commits/main/docs/privacy.md). Ask questions [here](https://github.com/BrydenIsNotSmart/mako/issues). Those are public, so leave out passwords and private addresses.
