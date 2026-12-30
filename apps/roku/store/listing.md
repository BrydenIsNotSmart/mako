# Mako in the Roku Streaming Store

What to enter at [developer.roku.com](https://developer.roku.com) under Developer Dashboard. The pictures are in this folder.

## App details

| Field | Enter |
| --- | --- |
| Name | Mako |
| Made for kids | No |
| Category | Movies & TV, or the closest one in the list |
| Age rating | Everyone or the lowest that is not "Kids". Mako brings no content of its own |
| Language | English |
| Countries | All that you want, but leave out Israel: a TV service there is already called mako |
| Needs internet | Yes |
| Customer sign-in | Yes, on the TV. No sign-up or payment with us. The analysis then warns that there is no enrollment in the Partner Payouts Program: that is only for apps that take money |
| Making money | I will not be monetizing |
| Privacy policy | https://makoserver.org/privacy |
| Terms, if required | https://makoserver.org/terms |
| Support | https://makoserver.org/support |
| Minimum firmware | 15.1.0. The app needs this because of `rsg_version=1.3` |

## Description on the device (245 of 300 characters)

```
Watch the movies, shows and music on your own Mako server, plus live TV and recordings from your own antenna tuner. Mako is free, with no ads and no subscription. It needs a Mako server on a computer at home and comes with no content of its own.
```

## Description on the web (1,070 of 1,500 characters)

```
Mako turns a computer at home into your own streaming service. It plays the movies, shows and music you keep there, and live TV from your own antenna tuner, on every TV in the house.

You need a Mako server. It is free and runs on a PC, a home server or a NAS, for example with Docker. Mako comes with no movies, shows or channels of its own.

- Continue where you stopped, on any device
- Everyone gets their own profile, list and favorites
- A TV guide with a live picture, and recording
- Pictures while you skip through a movie
- Skip intros, and go on to the next episode by itself
- Subtitles that follow your Roku's caption settings
- Music with lyrics
- Parental limits for each person

Private by design: no ads, no tracking, no Mako account. The app only talks to your own server.

How to start: install the server from github.com/BrydenIsNotSmart/mako, open Mako on your Roku, and pick your server. It is found by itself on your home network.

Mako is open source.

Pictures show films by the Blender Foundation and Blender Studio (studio.blender.org), CC BY.
```

## Pictures

Poster: `poster.png` (540 x 405), drawn by `build.mjs`, the same as the tile on the Roku home screen.

Screenshots (1920 x 1080), in this order: `1-home.jpg`, `2-live-tv.jpg`, `3-movie.jpg`, `4-player.jpg`, `5-library.jpg`, `6-who-is-watching.jpg`.

Everything in them is from open films by the Blender Foundation and Blender Studio, [CC BY](https://studio.blender.org/films/): Big Buck Bunny, Caminandes, Charge, Cosmos Laundromat, Elephants Dream, Sintel, Spring, Sprite Fright, Tears of Steel and Wing It!. The channels are made up. Never use pictures of other movies, shows or channels here.

## Notes for the reviewer

Fill in the address and password of the test server. Never commit them. The server has to stay up until the review is over.

```
Mako plays media from a server the customer runs at home (like other personal media players). It has no content of its own. The test server holds open films by Blender (CC BY), and its live channels are made from the same films.

SIGN IN
1. On "Find your server", choose "Enter the address" and type: <DEMO ADDRESS>
2. Name: press OK. Roku offers your email; choose "Use different email" and type: reviewer
3. Password: <DEMO PASSWORD>

TRY
- Home: Continue watching, New movies
- Browse, Movies: any film, then Resume or Play
- Live TV: the guide starts the last channel; OK is full screen
- Profile picture, top right: settings and Sign out

DEEP LINKS (after signing in)
movie-10 / movie
episode-1 / episode
show-2 / series
show-2 / season
channel-7986848f6d58 / livefeed

Accounts are made on the customer's own server, not by us. No purchases, no ads.
```

## Test credentials, deep linking and App Behavior Analysis

- **Test credentials:** user name `reviewer` (Roku wants at least five characters), the password, and the address of the test server in the description.
- **Deep linking:** the five lines above, one per media type.
- **App Behavior Analysis** needs two scripts for Roku's robot, one to sign in and one to sign out. They follow the format of [Roku's Remote Tool](https://devtools.web.roku.com/RokuRemote/), with at most 10 pauses, and type `script-login` and `script-password` where the credentials go. In the keyboard they go all the way down and then up to OK, because a Roku with voice typing starts one place higher. The sign-out script ends with "Another server", so the next run starts from the beginning.

## The package

Roku wants a `.pkg` signed on a Roku in developer mode, not the `.zip`. Every update has to be signed with **the same key**. Lose the key, or its password, and Mako can never be updated in the store.

1. Check the build with [Roku's Static Channel Analysis](https://developer.roku.com/docs/developer-program/dev-tools/static-analysis-tool.md). It must not show errors: `sca-cmd release/mako-roku.zip --severity info`
2. First time only: `genkey` on port 8080 of the Roku makes the key. Keep the password and the first `.pkg` in a safe place: together they bring the key back on another Roku (Utilities, Rekey).
3. Install `release/mako-roku.zip`, then package it on the Roku's own page, under Packager.
4. Upload the `.pkg` and set the minimum firmware.

Certification: https://developer.roku.com/docs/developer-program/certification/certification.md
