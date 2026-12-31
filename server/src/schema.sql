CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS users (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE, hash TEXT NOT NULL,
  admin INTEGER NOT NULL DEFAULT 0, hue INTEGER NOT NULL DEFAULT 264,
  max_age INTEGER, live INTEGER NOT NULL DEFAULT 1, libraries TEXT, created INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS faces (id TEXT PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, picture BLOB NOT NULL, created INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS sessions (
  id INTEGER PRIMARY KEY, token TEXT NOT NULL UNIQUE, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  device TEXT NOT NULL, platform TEXT NOT NULL, ip TEXT NOT NULL, created INTEGER NOT NULL, seen INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS invites (
  code TEXT PRIMARY KEY, created INTEGER NOT NULL, expires INTEGER NOT NULL,
  max_age INTEGER, live INTEGER NOT NULL DEFAULT 1, libraries TEXT);
CREATE TABLE IF NOT EXISTS libraries (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, paths TEXT NOT NULL, created INTEGER NOT NULL, scanned INTEGER, ads INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS titles (
  id INTEGER PRIMARY KEY, library_id INTEGER NOT NULL REFERENCES libraries(id) ON DELETE CASCADE,
  kind TEXT NOT NULL, key TEXT NOT NULL, title TEXT NOT NULL, sort TEXT NOT NULL, year INTEGER,
  overview TEXT NOT NULL DEFAULT '', tagline TEXT NOT NULL DEFAULT '', runtime INTEGER, rating REAL,
  certificate TEXT, age INTEGER, genres TEXT NOT NULL DEFAULT '[]', people TEXT NOT NULL DEFAULT '[]',
  poster TEXT, backdrop TEXT, logo TEXT, hue INTEGER, provider TEXT, provider_id TEXT,
  hint TEXT, state TEXT NOT NULL DEFAULT 'new', added INTEGER NOT NULL,
  UNIQUE (library_id, key));
CREATE INDEX IF NOT EXISTS titles_kind ON titles(kind, sort);
CREATE TABLE IF NOT EXISTS episodes (
  id INTEGER PRIMARY KEY, title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
  season INTEGER NOT NULL, number INTEGER NOT NULL, name TEXT NOT NULL DEFAULT '', overview TEXT NOT NULL DEFAULT '',
  aired TEXT, still TEXT, runtime INTEGER, added INTEGER NOT NULL, UNIQUE (title_id, season, number));
CREATE TABLE IF NOT EXISTS files (
  id INTEGER PRIMARY KEY, library_id INTEGER NOT NULL REFERENCES libraries(id) ON DELETE CASCADE,
  path TEXT NOT NULL, title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE,
  episode_id INTEGER REFERENCES episodes(id) ON DELETE CASCADE,
  size INTEGER NOT NULL, mtime INTEGER NOT NULL, duration REAL NOT NULL DEFAULT 0, probe TEXT NOT NULL, added INTEGER NOT NULL,
  UNIQUE (library_id, path));
-- What can be skipped in a file: a list of kind, start and end. `mates` is how many episodes it was compared with.
CREATE TABLE IF NOT EXISTS marks (
  file_id INTEGER PRIMARY KEY REFERENCES files(id) ON DELETE CASCADE, size INTEGER NOT NULL, mtime INTEGER NOT NULL, mates INTEGER NOT NULL DEFAULT 0, found TEXT NOT NULL);
-- Commercials found in the files of libraries that are looked through. Recordings have theirs in a file next to the video.
CREATE TABLE IF NOT EXISTS ads (
  file_id INTEGER PRIMARY KEY REFERENCES files(id) ON DELETE CASCADE, size INTEGER NOT NULL, mtime INTEGER NOT NULL, found TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS files_title ON files(title_id);
CREATE INDEX IF NOT EXISTS files_episode ON files(episode_id);
CREATE TABLE IF NOT EXISTS progress (
  user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, kind TEXT NOT NULL, item_id INTEGER NOT NULL,
  position REAL NOT NULL DEFAULT 0, duration REAL NOT NULL DEFAULT 0, watched INTEGER NOT NULL DEFAULT 0,
  updated INTEGER NOT NULL, PRIMARY KEY (user_id, kind, item_id));
CREATE TABLE IF NOT EXISTS mylist (
  user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE, added INTEGER NOT NULL, PRIMARY KEY (user_id, title_id));

-- A thumb up or down, only for what somebody is offered.
CREATE TABLE IF NOT EXISTS thumbs (
  user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE, up INTEGER NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (user_id, title_id));

CREATE TABLE IF NOT EXISTS sources (
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL, name TEXT NOT NULL, url TEXT NOT NULL, username TEXT, password TEXT,
  shift REAL NOT NULL DEFAULT 0, parent INTEGER REFERENCES sources(id) ON DELETE CASCADE,
  count INTEGER NOT NULL DEFAULT 0, error TEXT, refreshed INTEGER,
  -- How many channels can be open at once: what the source says, and what the owner says. 0 is unknown.
  streams INTEGER NOT NULL DEFAULT 0, streams_set INTEGER);
CREATE TABLE IF NOT EXISTS channels (
  id TEXT PRIMARY KEY, source_id INTEGER NOT NULL REFERENCES sources(id) ON DELETE CASCADE, ord INTEGER NOT NULL,
  num INTEGER NOT NULL, name TEXT NOT NULL, quality TEXT NOT NULL DEFAULT '', logo TEXT NOT NULL DEFAULT '', grp TEXT NOT NULL DEFAULT '',
  genre TEXT NOT NULL DEFAULT '', tvg TEXT NOT NULL DEFAULT '', alt TEXT NOT NULL DEFAULT '', url TEXT NOT NULL,
  ua TEXT NOT NULL DEFAULT '', referer TEXT NOT NULL DEFAULT '', guide INTEGER, codecs TEXT, stale INTEGER NOT NULL DEFAULT 0,
  -- Other addresses of the same channel, best first, for when its own does not answer. A JSON list.
  spares TEXT);
CREATE INDEX IF NOT EXISTS channels_guide ON channels(guide, ord);
CREATE INDEX IF NOT EXISTS channels_source ON channels(source_id);
CREATE TABLE IF NOT EXISTS guide_channels (
  id INTEGER PRIMARY KEY, source_id INTEGER NOT NULL REFERENCES sources(id) ON DELETE CASCADE, xid TEXT NOT NULL, names TEXT NOT NULL,
  UNIQUE (source_id, xid));
CREATE TABLE IF NOT EXISTS programmes (
  id INTEGER PRIMARY KEY, ch INTEGER NOT NULL REFERENCES guide_channels(id) ON DELETE CASCADE, start INTEGER NOT NULL, stop INTEGER NOT NULL,
  title TEXT NOT NULL, sub TEXT NOT NULL, descr TEXT NOT NULL, genre TEXT NOT NULL, icon TEXT NOT NULL,
  season INTEGER, episode INTEGER, fresh INTEGER, movie INTEGER NOT NULL DEFAULT 0, date TEXT NOT NULL DEFAULT '', pid TEXT NOT NULL DEFAULT '',
  -- 1 is live, 2 is a premiere
  tag INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS programmes_ch ON programmes(ch, start);
CREATE INDEX IF NOT EXISTS programmes_title ON programmes(title COLLATE NOCASE);
CREATE TABLE IF NOT EXISTS favorites (
  user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, channel_id TEXT NOT NULL, added INTEGER NOT NULL, PRIMARY KEY (user_id, channel_id));
-- Programmes somebody wants to be told about when they begin. `told` once the TVs were.
CREATE TABLE IF NOT EXISTS reminders (
  id INTEGER PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, channel_id TEXT NOT NULL, start INTEGER NOT NULL, stop INTEGER NOT NULL,
  title TEXT NOT NULL, sub TEXT NOT NULL, told INTEGER NOT NULL DEFAULT 0, UNIQUE (user_id, channel_id, start));
-- Teams somebody follows. A college or a club has one number for all it plays in, like "ncaa:12".
CREATE TABLE IF NOT EXISTS teams (
  user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, team TEXT NOT NULL, league TEXT NOT NULL, name TEXT NOT NULL, short TEXT NOT NULL,
  abbr TEXT NOT NULL, color TEXT NOT NULL, logo TEXT, added INTEGER NOT NULL, PRIMARY KEY (user_id, team));
CREATE TABLE IF NOT EXISTS rules (
  -- `channel_id` is where it was chosen; with `anywhere` other channels count too. `sid` is the show's number in American guides.
  -- `library_id` is where the videos go: 0 is the recordings folder, and empty is whatever the server is set to. `early` and `late` likewise.
  id INTEGER PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, channel_id TEXT NOT NULL, title TEXT NOT NULL,
  sid TEXT NOT NULL DEFAULT '', anywhere INTEGER NOT NULL DEFAULT 0, only_new INTEGER NOT NULL DEFAULT 0, library_id INTEGER, early INTEGER, late INTEGER,
  keep INTEGER NOT NULL DEFAULT 0, ads INTEGER NOT NULL DEFAULT 0, ord INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS recordings (
  id INTEGER PRIMARY KEY, user_id INTEGER, rule_id INTEGER REFERENCES rules(id) ON DELETE SET NULL,
  channel_id TEXT NOT NULL, channel TEXT NOT NULL, title TEXT NOT NULL, sub TEXT NOT NULL, descr TEXT NOT NULL, genre TEXT NOT NULL,
  start INTEGER NOT NULL, stop INTEGER NOT NULL, state TEXT NOT NULL DEFAULT 'scheduled', error TEXT,
  path TEXT, duration REAL NOT NULL DEFAULT 0, probe TEXT, thumb TEXT,
  season INTEGER, episode INTEGER, fresh INTEGER, movie INTEGER NOT NULL DEFAULT 0, date TEXT NOT NULL DEFAULT '', pid TEXT NOT NULL DEFAULT '',
  -- Where it goes and how much extra: empty is what the series, or else the server, says. `clash` says why it will probably be missed.
  library_id INTEGER, early INTEGER, late INTEGER, ads INTEGER, size INTEGER, clash TEXT, UNIQUE (channel_id, start));
-- What people watched, one row per sitting. Only the owner sees it.
CREATE TABLE IF NOT EXISTS watches (
  id INTEGER PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, kind TEXT NOT NULL, item TEXT NOT NULL, title_id INTEGER,
  title TEXT NOT NULL, sub TEXT NOT NULL, art TEXT, device TEXT NOT NULL, platform TEXT NOT NULL, local INTEGER NOT NULL, mode TEXT NOT NULL,
  duration REAL NOT NULL DEFAULT 0, started INTEGER NOT NULL, ended INTEGER NOT NULL, secs REAL NOT NULL DEFAULT 0, bytes INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS watches_started ON watches(started);
CREATE INDEX IF NOT EXISTS watches_user ON watches(user_id, ended);
-- What people asked for. `seasons` is a list of numbers for a show. `state` is waiting, approved, declined or done;
-- `stage`, `detail` and `progress` say how an approved one is getting on.
CREATE TABLE IF NOT EXISTS requests (
  id INTEGER PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, kind TEXT NOT NULL, tmdb INTEGER, tvdb INTEGER,
  title TEXT NOT NULL, year INTEGER, poster TEXT, backdrop TEXT, seasons TEXT, state TEXT NOT NULL DEFAULT 'waiting', stage TEXT NOT NULL DEFAULT '',
  detail TEXT NOT NULL DEFAULT '', progress REAL, note TEXT NOT NULL DEFAULT '', hidden INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL, updated INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS requests_state ON requests(state);
-- Pictures for scrubbing, in data/previews/<key>.bif. `key` is a file's id, or a recording's made negative. No pictures (`count` 0) means the file could not be read.
CREATE TABLE IF NOT EXISTS previews (key INTEGER PRIMARY KEY, size INTEGER NOT NULL, mtime INTEGER NOT NULL, every REAL NOT NULL, count INTEGER NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL, made INTEGER NOT NULL);
-- What shows from TVmaze are called elsewhere. tmdb: 0 when TMDB does not have it, empty when it was not asked.
CREATE TABLE IF NOT EXISTS twins (maze INTEGER PRIMARY KEY, tmdb INTEGER, tvdb INTEGER, asked INTEGER NOT NULL);
-- Films that belong together. `key` is `tmdb:` and TMDB's number, or `nfo:` and the folded name from the films' NFO files.
-- `parts` lists every film in it, also those not on the server, oldest first; NFO collections only have what is here.
CREATE TABLE IF NOT EXISTS collections (
  id INTEGER PRIMARY KEY, key TEXT NOT NULL UNIQUE, name TEXT NOT NULL, overview TEXT NOT NULL DEFAULT '', poster TEXT, backdrop TEXT,
  parts TEXT NOT NULL DEFAULT '[]', refreshed INTEGER);
-- The next episode of a show, as far as it is known. `source` is who was asked, so another match asks again. `date` is empty when nothing is announced.
CREATE TABLE IF NOT EXISTS coming (
  title_id INTEGER PRIMARY KEY REFERENCES titles(id) ON DELETE CASCADE, source TEXT NOT NULL, date TEXT, season INTEGER NOT NULL DEFAULT 0, number INTEGER NOT NULL DEFAULT 0,
  name TEXT NOT NULL DEFAULT '', still TEXT, network TEXT NOT NULL DEFAULT '', ended INTEGER NOT NULL DEFAULT 0, checked INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS coming_date ON coming(date);
-- Lists people put together themselves. `shared` ones can be watched by everybody here, each seeing only what they may.
CREATE TABLE IF NOT EXISTS playlists (
  id INTEGER PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, name TEXT NOT NULL, shared INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL, updated INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS playlist_items (
  id INTEGER PRIMARY KEY, playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE, ord INTEGER NOT NULL, kind TEXT NOT NULL, item_id INTEGER NOT NULL, UNIQUE (playlist_id, kind, item_id));
-- Taken out of Continue watching. It comes back once it is played again.
CREATE TABLE IF NOT EXISTS passed (
  user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, title_id INTEGER NOT NULL REFERENCES titles(id) ON DELETE CASCADE, at INTEGER NOT NULL, PRIMARY KEY (user_id, title_id));
-- Subtitles that were found online, kept in data/subs/found/<id>.srt.
CREATE TABLE IF NOT EXISTS found_subs (
  id INTEGER PRIMARY KEY, file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE, lang TEXT NOT NULL, title TEXT NOT NULL, source TEXT NOT NULL, user_id INTEGER, added INTEGER NOT NULL, UNIQUE (file_id, source));
CREATE INDEX IF NOT EXISTS watches_title ON watches(title_id);
-- SQLite gives the number of a deleted row to the next one, so what people watched has to go with it. Otherwise a new film would begin half watched.
CREATE TRIGGER IF NOT EXISTS titles_gone AFTER DELETE ON titles BEGIN
  DELETE FROM progress WHERE kind = 'movie' AND item_id = OLD.id; DELETE FROM playlist_items WHERE kind = 'movie' AND item_id = OLD.id; UPDATE watches SET title_id = NULL WHERE title_id = OLD.id; END;
CREATE TRIGGER IF NOT EXISTS episodes_gone AFTER DELETE ON episodes BEGIN
  DELETE FROM progress WHERE kind = 'episode' AND item_id = OLD.id; DELETE FROM playlist_items WHERE kind = 'episode' AND item_id = OLD.id; END;
-- Music. An artist here is whoever an album is by. `related` and `popular` are names and songs from online, matched with what is here when they are shown.
CREATE TABLE IF NOT EXISTS music_artists (
  id INTEGER PRIMARY KEY, library_id INTEGER NOT NULL REFERENCES libraries(id) ON DELETE CASCADE, key TEXT NOT NULL, name TEXT NOT NULL, sort TEXT NOT NULL,
  image TEXT, hue INTEGER, bio TEXT NOT NULL DEFAULT '', mbid TEXT, related TEXT NOT NULL DEFAULT '[]', popular TEXT NOT NULL DEFAULT '[]', edits TEXT, state TEXT NOT NULL DEFAULT 'new', added INTEGER NOT NULL,
  UNIQUE (library_id, key));
CREATE TABLE IF NOT EXISTS albums (
  id INTEGER PRIMARY KEY, library_id INTEGER NOT NULL REFERENCES libraries(id) ON DELETE CASCADE, artist_id INTEGER NOT NULL REFERENCES music_artists(id) ON DELETE CASCADE,
  key TEXT NOT NULL, title TEXT NOT NULL, sort TEXT NOT NULL, year INTEGER, genres TEXT NOT NULL DEFAULT '[]', cover TEXT, hue INTEGER, kind TEXT NOT NULL DEFAULT 'album', label TEXT NOT NULL DEFAULT '',
  edits TEXT, state TEXT NOT NULL DEFAULT 'new', added INTEGER NOT NULL, UNIQUE (artist_id, key));
CREATE INDEX IF NOT EXISTS albums_added ON albums(added);
-- `tags` is what the file says about itself. `people` is everybody on it, folded and between bars, to find what someone appears on.
-- `gain` is how many decibels louder or quieter it has to be to match the others; empty is not known yet.
CREATE TABLE IF NOT EXISTS tracks (
  id INTEGER PRIMARY KEY, library_id INTEGER NOT NULL REFERENCES libraries(id) ON DELETE CASCADE, album_id INTEGER REFERENCES albums(id) ON DELETE SET NULL,
  path TEXT NOT NULL, size INTEGER NOT NULL, mtime INTEGER NOT NULL, tags TEXT NOT NULL, title TEXT NOT NULL, sort TEXT NOT NULL, artist TEXT NOT NULL DEFAULT '', people TEXT NOT NULL DEFAULT '',
  disc INTEGER NOT NULL DEFAULT 1, number INTEGER NOT NULL DEFAULT 0, duration REAL NOT NULL, format TEXT NOT NULL, kbps INTEGER NOT NULL, rate INTEGER NOT NULL, bits INTEGER NOT NULL, channels INTEGER NOT NULL,
  gain REAL, explicit INTEGER NOT NULL DEFAULT 0, added INTEGER NOT NULL, UNIQUE (library_id, path));
CREATE INDEX IF NOT EXISTS tracks_album ON tracks(album_id, disc, number);
-- What was listened to, one row per time.
CREATE TABLE IF NOT EXISTS spins (user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, track_id INTEGER NOT NULL REFERENCES tracks(id) ON DELETE CASCADE, at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS spins_user ON spins(user_id, at);
CREATE INDEX IF NOT EXISTS spins_track ON spins(track_id, user_id);
CREATE TABLE IF NOT EXISTS hearts (user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, kind TEXT NOT NULL, item_id INTEGER NOT NULL, added INTEGER NOT NULL, PRIMARY KEY (user_id, kind, item_id));
-- Words that were found online. Empty ones are not looked for again until some weeks have passed.
CREATE TABLE IF NOT EXISTS lyrics (track_id INTEGER PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE, words TEXT NOT NULL, at INTEGER NOT NULL);
CREATE TRIGGER IF NOT EXISTS tracks_gone AFTER DELETE ON tracks BEGIN DELETE FROM playlist_items WHERE kind = 'track' AND item_id = OLD.id; DELETE FROM hearts WHERE kind = 'track' AND item_id = OLD.id; END;
CREATE TRIGGER IF NOT EXISTS albums_gone AFTER DELETE ON albums BEGIN DELETE FROM hearts WHERE kind = 'album' AND item_id = OLD.id; END;
CREATE TRIGGER IF NOT EXISTS artists_gone AFTER DELETE ON music_artists BEGIN DELETE FROM hearts WHERE kind = 'artist' AND item_id = OLD.id; END;
