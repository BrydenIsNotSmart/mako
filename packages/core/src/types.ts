import type { Style, Who } from './theme.ts';
import type { Album, MusicHits } from './music.ts';

export type Kind = 'movie' | 'show';
export type PlayKind = 'movie' | 'episode' | 'channel' | 'recording' | 'extra';

export interface User { id: number; name: string; admin: boolean; hue: number; /** A drawing's name, `photo:…`, or nothing for the first letters. Servers before the looks do not have it. */ face?: string; maxAge: number | null; live: boolean; libraries: number[] | null; /** Works away from home */ remote: boolean; record: boolean; request: Asking; /** May keep copies on their own devices. Older servers leave it out */ download?: boolean; /** Devices at once, 0 is any number */ streams: number; paused: boolean; seen?: number | null }
/** Discover and requests: 0 is off, 1 needs the owner's yes, 2 starts straight away. */
export type Asking = 0 | 1 | 2;
export interface Me extends User { /** How this person wants Mako to look, on every device. Older servers do not have it. */ look?: Partial<Style>; addresses: Addresses; local: boolean; hasLive: boolean; /** There is a music library this person may open. Older servers have none. */ hasMusic?: boolean; /** Keeps libraries of one kind separate. Older servers cannot do that and leave it out. */ apart?: boolean; /** Whether there is a Discover page */ discover: boolean; /** The server can look for subtitles on the internet. Missing on servers from before playlists, extras and downloads */ findsSubs?: boolean; asks: { movie: boolean; show: boolean; /** Older servers leave it out */ music?: boolean }; /** Requests the owner has not answered yet */ waiting: number }
export interface Addresses { lan: string | null; remote: string | null }
export interface ServerInfo { app: 'mako'; id: string; name: string; version: string; /** Nobody has made the owner account yet. */ setup: boolean; local: boolean; users: Who[] }

export interface Card {
  id: number; kind: Kind; title: string; year: number | null; poster: string | null; backdrop: string | null; logo: string | null; hue: number | null;
  genres: string[]; certificate: string | null; runtime: number | null; rating: number | null; watched: boolean; left: number; progress: number | null;
  overview?: string; episode?: Episode; /** On the home row of collections: which one it continues */ partOf?: string; /** What is new about a show, on the home page */ note?: string; /** The next episode, on the row and the page of what is coming */ coming?: Coming | null; /** Others are watching this right now */ together?: { code: string; kind: 'movie' | 'episode' | 'recording' | 'channel'; id: number | string; who: string[] };
}
/** What airs next of a show, or when a film comes out. `when` is the day in words, like "Tomorrow". */
export interface Coming { date: string; when: string; season?: number; number?: number; name?: string; still?: string | null; network?: string }
/** On the page of everything that is coming. A film of a collection is not here yet, so it has no id and leads to its collection. */
export type ComingItem = (Omit<Card, 'id'> & { id?: number; coming: Coming; tmdb?: number; collection?: number });
/** When a title is on Live TV. */
export interface Airtime { id: number; start: number; stop: number; sub: string; season: number | null; episode: number | null; fresh: boolean | null; channelId: string; channel: string; num: number; logo: boolean }
export interface Reminder { id: number; channelId: string; channel: string; num: number; logo: boolean; start: number; stop: number; title: string; sub: string }
export interface Episode { id: number; titleId: number; season: number; number: number; name: string; overview: string; aired: string | null; still: string | null; runtime: number | null; watched: boolean; progress: number | null; /** Present when an episode has more than one file */ files?: MediaFile[] }
export interface MediaFile { id: number; size: number; duration: number; path?: string; /** Edition parsed from the file name (Director's Cut, Extended, …) */ edition?: string | null; video: { codec: string; width: number; height: number; hdr: boolean; hlg?: boolean; dolby?: number; bits: number } | null; audio: { codec: string; channels: number; lang: string; title: string }[]; subs: { lang: string; title: string }[] }
export interface Person { name: string; role: string; image: string | null }
/** Somebody in front of or behind the camera, with what they are in here and elsewhere. */
export interface PersonPage { name: string; image: string | null; bio: string; born: string | null; died: string | null; place: string | null; work: string | null; here: (Card & { role: string })[]; away: Find[] }
/** A film or episode in a playlist. `entry` is its place there, since the same one can be in it twice. */
export interface QueueItem { entry: number; kind: 'movie' | 'episode'; id: number; titleId: number; title: string; year: number | null; poster: string | null; backdrop: string | null; season: number | null; number: number | null; name: string; still: string | null; runtime: number | null; watched: boolean; progress: number | null }
export interface Playlist { id: number; name: string; shared: boolean; updated: number; mine: boolean; by: string; count: number; minutes: number; art: string[]; /** Whether what was asked about is in it already */ holds?: boolean }
export interface PlaylistPage extends Playlist { items: QueueItem[]; next: QueueItem | null }
/** Trailers and the like: files next to the film, and videos on YouTube. */
export interface Extras { here: { id: string; name: string; what: string }[]; web: { youtube: string; name: string; what: string; image?: string }[] }
export interface FoundSub { id: number; lang: string; name: string; downloads: number; /** Made for exactly this file */ exact: boolean; sdh: boolean; foreign: boolean; machine: boolean; trusted: boolean; here: boolean }
/** A copy for one device. `making` means the server converts it first. */
export interface Download { id: string; state: 'waiting' | 'making' | 'ready' | 'failed'; progress: number; size: number; ext: string; duration: number; quality: number; url: string; error: string; kind: 'movie' | 'episode'; item: number; file: number; titleId: number; title: string; year: number | null; poster: string | null; backdrop: string | null; season: number | null; number: number | null; name: string | null; still: string | null; subs: SubTrack[]; markers: Marker[]; over: number | null; chapters: { start: number; end: number; title: string }[] }
/** What can be chosen for a title by hand. */
export interface ArtChoice { poster: { src: string; small: string }[]; backdrop: { src: string; small: string }[]; logo: { src: string; small: string }[]; edited: string[]; sort: string }
export interface Title extends Card { overview: string; tagline: string; people: Person[]; listed: boolean; /** A thumb up or down. Older servers leave it out */ thumb?: boolean | null; coming?: Coming | null; /** There will not be more of this show */ over?: boolean; showings?: Airtime[]; state: string; files: MediaFile[]; similar: Card[]; /** Where Discover has this show, to ask for more of it */ find?: string | null; position?: number; next?: Episode | null; episodes?: Episode[]; /** The films it belongs with. Older servers leave it out */ collection?: CollectionPage | null }
/** A film of a collection that is not on the server. `request` is someone's request for it, if any */
export interface MissingPart { here: false; tmdb: number; title: string; year: number | null; poster: string | null; overview: string; soon: boolean; date: string; request: Pick<Request, 'state' | 'stage' | 'detail' | 'progress' | 'note'> | null }
export type CollectionItem = (Card & { here: true }) | MissingPart;
export interface Collection { id: number; name: string; poster: string | null; backdrop: string | null; have: number; total: number; watched: number }
export interface CollectionPage extends Collection { items: CollectionItem[]; overview?: string; /** Where to carry on */ next?: Card | null; /** May ask for the missing ones */ ask?: boolean }
/** One tile of the Browse page: everything of one kind, or one library for those who keep them separate. `library` 0 is all of them. */
export interface Shelf { library: number; kind: LibraryKind; name: string; /** Movies, shows or albums. Older servers do not say */ count: number | null; /** The newest posters or covers */ art: string[]; hue: number | null }
export interface Shelves { items: Shelf[]; apart: boolean; /** Some kind has more than one library, so keeping them separate makes a difference */ several: boolean }
export interface Row { id: string; title: string; items: Card[] }
export interface Home { continue: Card[]; hero: Card[]; rows: Row[]; empty: boolean; /** Albums played last, and new ones. Null without a music library */ music?: { again: Album[]; new: Album[] } | null }
export interface Page { total: number; items: Card[]; genres: string[]; decades?: number[]; /** Where each letter begins, in a long list by name */ letters?: [string, number][] }

export interface ProgrammeHit { id: number; start: number; stop: number; title: string; sub: string; genre: string; channelId: string; channel: string; logo: boolean }
export interface ChannelHit { id: string; num: number; name: string; genre: string; logo: boolean }
export interface EpisodeHit { id: number; titleId: number; season: number; number: number; name: string; show: string; still: string }
export interface SearchResult { titles: Card[]; episodes: EpisodeHit[]; channels: ChannelHit[]; programmes: ProgrammeHit[]; music?: MusicHits | null }

/** id, number, name, quality, group index, genre, guide id (0 when none), has a logo */
export type ChannelRow = [string, number, string, string, number, string, number, 0 | 1];
/** id, start, stop, title, subtitle, genre */
/** id, start, stop, title, episode name, genre, and from newer servers season, episode, whether it is new (1, 0 or null when the guide does not say), whether it is a movie, and 1 for live or 2 for a premiere */
export type ShowRow = [number, number, number, string, string, string, (number | null)?, (number | null)?, (number | null)?, number?, number?];
export interface LineupData { groups: string[]; channels: ChannelRow[]; favorites: string[]; horizon: number | null }
export interface Programme { id: number; guide: number; start: number; stop: number; title: string; sub: string; desc: string; genre: string; icon: string; season: number | null; episode: number | null; fresh: boolean | null; movie: boolean; date: string }
export interface OnNow { id: string; num: number; name: string; logo: boolean; genre: string; programme: { id: number; start: number; stop: number; title: string; sub: string } | null }
/** `id` is empty for a team no league knows: it can be shown, not followed. A college has one for all its sports, and a club one for all its cups. */
export interface Team { id: string; league: string; name: string; short: string; abbr: string; /** Six digits, or empty */ color: string; logo: string | null }
export interface Player extends Team { score: string | null; /** Among the best 25 colleges, or 0 */ rank: number; won: boolean; /** Followed by this person */ mine: boolean; /** Six digits: the colour of its half of a card, and the logo that can be seen on it. Older servers have neither */ back?: string; mark?: string | null }
/** A channel that has a game. */
export interface GamePlace { id: string; num: number; name: string; quality: string; logo: boolean; programme: number; start: number; stop: number; title: string; /** What is different here, like another commentary */ note: string }
export interface Game { id: string; league: string; state: 'live' | 'next' | 'over'; start: number; stop: number; /** "2nd 6:52" or "Final" */ detail: string; /** "Pop-Tarts Bowl" */ note: string; away: Player; home: Player; on: GamePlace[]; /** Not within the next day. Only there because of a followed team */ far: boolean }
/** Something that is on right now: `id`, `num`, `name` and `logo` are the channel's. */
export interface Airing { programme: number; start: number; stop: number; title: string; sub: string; season: number | null; episode: number | null; fresh: boolean | null; movie: boolean; tag: number; year: number | null; art: string | null; id: string; num: number; name: string; logo: boolean }
export interface OnPage { /** Scores are looked up, so teams have logos and can be followed */ scores: boolean; teams: Team[]; leagues: { id: string; name: string }[]; games: Game[]; rows: { id: string; title: string; items: Airing[] }[] }
export interface Leagues { leagues: { id: string; name: string }[]; teams: Team[] }
export interface Recording { id: number; ruleId: number | null; channelId: string; channel: string; title: string; sub: string; desc: string; genre: string; start: number; stop: number; state: 'scheduled' | 'recording' | 'saving' | 'done' | 'failed'; error: string | null; duration: number; still: string | null;
  userId: number | null; season: number | null; episode: number | null; fresh: boolean | null; movie: boolean; date: string; /** Why it will probably be missed */ clash: string | null; library: number; early: number; late: number; ads: boolean; size: number | null; /** Where it is in its library */ play: { kind: 'movie' | 'episode'; id: number } | null; titleId: number | null }
/** `early` and `late` are seconds, `library` 0 is the recordings folder, and `keep` 0 is every episode. */
export interface RecordOptions { library: number; onlyNew: boolean; anywhere: boolean; early: number; late: number; keep: number; ads: boolean }
export interface Rule extends RecordOptions { id: number; userId: number; title: string; channelId: string; channel: string; recorded: number }
export interface Recordings { recordings: Recording[]; rules: Rule[]; places: { id: number; name: string; kind: Kind; /** Mako may write there */ ready: boolean }[]; defaults: { shows: number; movies: number; early: number; late: number; ads: boolean }; findsAds: boolean }

export interface Caps { containers: string[]; video: string[]; audio: string[]; hdr: boolean; surround: boolean; /** Wants MPEG-TS pieces, and a channel's list to begin at the moment it asked for */ ts?: boolean; /** The most it manages of each kind of video. `rate` is in pixels per second. */ most?: Record<string, { width: number; height: number; rate: number; bits: number }>; /** Shows Dolby Vision itself */ dolby?: boolean; /** Plays anything in a file by itself: every sound track, 10-bit and interlaced pictures */ whole?: boolean }
export interface AudioTrack { index: number; lang: string; title: string; codec: string; channels: number; default: boolean }
export interface SubTrack { id: string; lang: string; title: string; forced: boolean; default: boolean; text: boolean; index?: number; url: string | null; /** Added from the internet */ found?: boolean }
export interface Marker { kind: 'intro' | 'recap' | 'credits' | 'ads'; start: number; end: number }
/** What is buffered of a live channel, on its own timeline, and the server's clock at `edge`. */
export interface AirWindow { from: number; edge: number; now: number }
export interface PlaySession {
  id: string; mode: 'direct' | 'remux' | 'transcode'; url: string; hls: boolean; live?: boolean; window?: AirWindow; signal?: Signal | null; offset: number; start: number; duration: number; title: string; subtitle: string; titleId?: number | null; art?: string | null;
  audio: AudioTrack[]; audioIndex: number | null; subs: SubTrack[]; markers: Marker[]; chapters: { start: number; end: number; title: string }[]; height: number;
  next?: { id: number; season: number | null; number: number | null; name: string; still: string | null; /** Only in a playlist */ kind?: 'movie' | 'episode'; title?: string } | null; /** Which version of it this is */ file?: number | null;
  /** Pictures for scrubbing, once the server has made them */ previews?: Previews | null;
}
/** `url` plus a number and `.jpg` is one picture; `bif` is all of them in one file. */
export interface Previews { every: number; count: number; width: number; height: number; url: string; /** All of them in one file. A channel has none: its pictures are counted from 1970 and never end */ bif?: string }

/** What a player can say about how it is going. Apps differ in what they know; the rest is left out. `buffer` is seconds, `bandwidth` kbit/s. */
export interface Engaged { buffer?: number; bandwidth?: number; dropped?: number; frames?: number; width?: number; height?: number; fps?: number; decoder?: string; /** Trouble it got over by itself */ recovered?: number }
/** The same with what is counted for every player: times it had to wait, seconds waited, errors, and seconds until the first picture. */
export interface Measured extends Omit<{ [K in keyof Engaged]?: Engaged[K] | null }, 'recovered'> { stalls: number; stalled: number; errors: number; startup?: number | null }
export interface Mishap { t: number; at: number; kind: 'wait' | 'drop' | 'error' | 'source'; n: number }
/** What a video is made of and what the server turns it into, in words. */
export interface Made { why: string; codec: string | null; height: number | null; source: { container: string; video: string; picture: string; kbps: number; audio: string }; sent: { container: string; video: string; audio: string; encoder: string } }
/** One stream, close up. */
export interface Look extends Made { mode: PlaySession['mode']; kbps: number; bytes: number; started: number; ahead: number | null; channel: Tuned | null; heard: Measured | null; events: Mishap[]; past: { t: number; kbps: number; buffer: number | null }[] }

export interface Task { stage: string; done: number; total: number; running: boolean; problems: string[] }
/** `mixed` has both movies and shows. Older servers do not know it. */
export type LibraryKind = Kind | 'mixed' | 'music';
export interface Library { id: number; name: string; kind: LibraryKind; paths: string[]; scanned: number | null; titles: number; files: number; size: number; /** How many of the titles are shows, in a mixed one */ shows?: number | null; task: Task | null; /** Whether its files are looked through for commercials. An older server does not say. */ ads?: boolean; adsFound?: { done: number; now: string } | null }
export interface Folder { path: string; parent: string | null; dirs: string[] }
export interface Source { id: number; kind: 'playlist' | 'guide' | 'xtream' | 'hdhomerun'; name: string; host: string; shift: number; parent: number | null; count: number; error: string | null; refreshed: number | null; busy: number | null; /** Channels open at once: what the source allows, what the owner said, and what is in use. 0 is unknown. */ streams: number; streamsSet: number | null; used: number; /** Other addresses of its channels. Only for a playlist straight from Dispatcharr, and only from a newer server. */ backups?: { key: boolean; channels: number } | null }
export interface Sources { matched: number; channels: number; sources: Source[] }
export interface Stream { id: string; user: string; kind: PlayKind | 'track'; item: string; label: string; art: string | null; mode: PlaySession['mode']; local: boolean; position: number; duration: number; paused: boolean; started: number; behind: number | null; session: number; device: string; platform: string; hue: number; face?: string; /** What made converting necessary */ why: string; kbps: number; height: number | null; /** A TV that messages can be sent to */ on: boolean; facts: Made; /** Null for an app from before it counted */ heard: Measured | null; ahead: number | null }
/** How well the antenna gets a channel, in percent. `bars` is 1 to 4, and `clean` is below 100 while parts of the picture are lost. */
export interface Signal { strength: number; quality: number; clean: number; bars: number; word: string }
export interface SignalRow { id: string; num: number; name: string; antenna: string; strength: number | null; quality: number | null; bars: number; word: string; /** Null when it is from the tuner's last scan */ at: number | null; live: boolean }
export interface Signals { boxes: { host: string; name: string; tuners: number; used: number; channels: SignalRow[] }[]; measuring: { done: number; all: number } | null }
export interface Tuned { channel: string; /** Only for a channel from an antenna */ signal?: Signal | null; name: string; viewers: number; recording: boolean; buffered: number; kbps: number; /** Times the connection broke since it was tuned */ drops: number; /** The longest it sent nothing lately */ silence: number | null; video: string }
export interface Step { state: '' | 'ok' | 'working' | 'manual' | 'problem'; detail: string }
export interface RemoteStatus { state: 'off' | 'working' | 'ready' | 'problem' | ''; url: string | null; ip: string | null; router: Step; certificate: Step }
export interface Status { streams: Stream[]; tuners: Tuned[]; tasks: { library: string; task: Task }[]; remote: RemoteStatus; encoder: string; /** How many files were searched for intros and credits, and what is being looked at */ marks: { all: number; done: number; now: string }; /** The same for pictures for scrubbing. Older servers leave it out */ previews?: { all: number; done: number; now: string }; disk: { free: number; total: number } | null; movies: number; shows: number; episodes: number; users: number; version: string; started: number }
export interface Settings { name: string; language: string; tmdb: boolean; /** The owner entered a key, rather than using the one Mako came with */ tmdbOwn: boolean; remote: boolean; upnp: boolean; host: string; duckdns: boolean; externalPort: number; publicUrl: string; remoteKbps: number; hardware: string; recordDir: string; padBefore: number; padAfter: number; timeshift: number; shareTvs: boolean; showNames: boolean; maxStreams: number; maxConverts: number; /** Requests per person a week, 0 is any number */ requestLimit: number; /** Where messages go. Older servers leave it out */ alerts?: Alert[]; /** Optional Jellyfin compatibility bridge */ jellyfin?: boolean; jellyfinPort?: number; jellyfinError?: string | null; keepDays: number; recordShows: number; recordMovies: number; findAds: boolean; /** The server has what it takes to find commercials */ findsAds: boolean; findMarks: boolean; /** Scores and team logos in Live TV. Older servers do not have it */ scores?: boolean; /** Pictures for scrubbing. Older servers leave it out */ previews?: boolean; /** OpenSubtitles is set up, and with whose account */ subs?: boolean; subsUser?: string; guideHours: number; tlsPort: number; addresses: Addresses }
export interface Device { id: number; device: string; platform: string; ip: string; seen: number; created: number }
export interface Match { provider: string; id: string; title: string; year: number | null; overview: string; poster: string | null }
export interface Access { maxAge: number | null; live: boolean; libraries: number[] | null; remote: boolean; record: boolean; request: Asking; download?: boolean; streams: number }
export interface SignedIn extends Device { user: string; hue: number; face?: string; current: boolean; on: boolean }
export interface Health { every: number; past: { t: number; cpu: number; mem: number; kbps: number }[]; memory: number | null; cores: number; started: number; known: boolean }
export interface Storage { drives: { holds: string[]; free: number; total: number }[]; libraries: { name: string; kind: LibraryKind; size: number; files: number }[]; recordings: number; rewind: number; artwork: number; database: number; backups?: number }
/** Copies of the database the server made by itself. `before` is the version whose update it came before. */
export interface Backups { copies: { name: string; at: number; size: number; before: string | null }[]; failed: string | null }
export interface Sum { secs: number; plays: number; people: number; converted: number; away: number; bytes: number }
export interface Stats {
  from: number; days: number; /** The day it is where the server is */ today?: string; since: number | null; total: Sum; before: Sum; /** Day, kind, seconds */ byDay: [string, PlayKind, number][]; /** Weekday (0 is Sunday), hour, seconds */ hours: [number, number, number][];
  titles: { kind: PlayKind; title: string; titleId: number | null; art: string | null; secs: number; plays: number; people: number }[]; channels: { id: string; title: string; secs: number; plays: number; people: number }[];
  people: { id: number; name: string; hue: number; face?: string; secs: number; plays: number; last: number }[]; devices: { name: string; platform: string; secs: number; plays: number }[];
  /** Only what apps reported on. `name` in byDay is the day. */ quality: { total: Well; before: Well; byDay: (Well & { name: string })[]; items: (Well & { name: string })[]; devices: (Well & { name: string })[] };
  /** Name, seconds, plays */ codecs: [string, number, number][]; reasons: [string, number, number][]; modes: [PlaySession['mode'], number, number][];
}
export interface Well { plays: number; smooth: number; stalls: number; stalled: number; errors: number; secs: number; dropped: number; frames: number; startup: number | null }
export interface Watch { id: number; user: string; hue: number; face?: string; kind: PlayKind; title: string; sub: string; titleId: number | null; device: string; platform: string; local: boolean; mode: PlaySession['mode']; started: number; ended: number; secs: number; duration: number; bytes: number; stalls: number | null; stalled: number | null; errors: number | null; startup: number | null; dropped: number | null; frames: number | null; facts: Made | null; events: Mishap[] | null }
export interface History { total: number; items: Watch[] }
export interface LogLine { t: number; level: 'info' | 'warn' | 'error'; text: string }

/** Something this person watched themselves. */
export interface Seen { id: number; kind: PlayKind; item: string; title: string; sub: string; titleId: number | null; art: string | null; device: string; ended: number; secs: number; duration: number }

/** Where something from outside is on its way to this server. */
export type FindState = '' | 'waiting' | 'coming' | 'here';
/** What can be found and asked for. Only servers that work with Lidarr have the last two. */
export type FindKind = Kind | 'album' | 'artist';
export type DiscoverKind = Kind | 'music';
/** Something that does not have to be on the server. `id` is its number at TMDB, or like tvdb-123. For music it is the one from MusicBrainz, or like dz-123. */
export interface Find { kind: FindKind; id: string; title: string; year: number | null; date: string | null; overview: string; poster: string | null; backdrop: string | null; rating: number | null; genres: string[]; titleId: number | null; state: FindState | 'partly'; progress: number | null;
  /** Only for music: whoever an album is by, and where to find them */ artist?: string; artistId?: string | null; what?: 'album' | 'single' | 'ep' | 'live' | 'compilation' | 'remix' | ''; explicit?: boolean; /** The album or artist on this server */ musicId?: number | null }
export interface FindSong { title: string; artist: string; duration: number; explicit: boolean }
export interface FindSeason { number: number; episodes: number | null; aired: string | null; have: number; state: FindState | 'partly' }
export interface FindFull extends Find { tagline: string; runtime: number | null; certificate: string | null; people: Person[]; logo: string | null; /** A YouTube video */ trailer: string | null; network: string | null; hue: number | null; seasons: FindSeason[]; requests: Request[]; similar: Find[]; /** Whether this person can ask for it */ may: boolean;
  /** Everything an artist made */ albums?: Find[]; /** What is on an album */ tracks?: FindSong[]; songs?: number; duration?: number; /** How many of its songs are here */ have?: number }
export interface Discover { rows: { id: string; title: string; items: Find[]; more: boolean }[]; genres: { row: string; name: string }[]; /** What there is to look through. Older servers only have movies and shows */ kinds?: DiscoverKind[] }
export interface FindPage { title: string; items: Find[]; page: number; pages: number }
export interface Request {
  id: number; kind: FindKind; ref: string; title: string; year: number | null; poster: string | null; backdrop: string | null; seasons: number[]; /** Whoever an album is by */ artist?: string; /** Which ones of an artist */ albums?: { id: string; title: string }[]; musicId?: number | null; state: 'waiting' | 'approved' | 'declined' | 'done'; stage: '' | 'looking' | 'soon' | 'downloading' | 'importing' | 'arriving' | 'problem' | 'lost';
  detail: string; progress: number | null; /** What the owner said when declining */ note: string; created: number; updated: number; user: string; hue: number; face?: string; mine: boolean; titleId: number | null;
}
export interface Requests { items: Request[]; /** How many more this week, null is any number */ left: number | null; trouble: string[] }
/** Radarr, Sonarr or Lidarr, as the owner set it up */
export type GetApp = { on: false } | { on: true; url: string; version?: string; profile: number; folder: string; error: string | null; /** Only for Lidarr: which kinds of releases it follows */ releases?: number; releaseKinds?: { id: number; name: string }[]; profiles: { id: number; name: string }[]; folders: { path: string; free: number | null }[] }

export type AlertKind = 'discord' | 'ntfy' | 'webhook';
export type AlertEvent = 'added' | 'requests' | 'recordings' | 'problems';
/** One place the server sends messages to. */
export interface Alert { id: string; name: string; kind: AlertKind; url: string; events: AlertEvent[] }

export interface RecapTop { title: string; art: string | null; hours: number; times: number; id: number | null; kind: string }
/** Somebody's own year: hours are hours, shares go from 0 to 1, days are seconds since 1970. */
export interface Recap {
  year: number; years: number[]; name: string; hours: number; sittings: number; days: number; streak: number; lastYear: number | null;
  split: { movies: number; shows: number; live: number; recordings: number }; movies: number; episodes: number; shows: number; channels: number;
  topShows: RecapTop[]; topMovies: RecapTop[]; topChannels: RecapTop[]; genres: { name: string; hours: number }[];
  months: number[]; hoursOfDay: number[]; weekdays: number[]; peak: number; busiest: { day: number; hours: number } | null; binge: { title: string; episodes: number } | null; kind: string;
}
