package app.mako.caps

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSourceBitmapLoader
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.HttpDataSource
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.upstream.DefaultLoadErrorHandlingPolicy
import androidx.media3.exoplayer.upstream.LoadErrorHandlingPolicy
import androidx.media3.extractor.DefaultExtractorsFactory
import androidx.media3.session.CacheBitmapLoader
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import com.facebook.react.bridge.Arguments
import com.facebook.react.bridge.ReactContext
import com.facebook.react.jstasks.HeadlessJsTaskConfig
import com.facebook.react.jstasks.HeadlessJsTaskContext
import expo.modules.kotlin.records.Field
import expo.modules.kotlin.records.Record

class SongRecord : Record {
  @Field val n: Int = 0
  @Field val url: String = ""
  @Field val level: Float = 1f
  @Field val title: String = ""
  @Field val artist: String = ""
  @Field val album: String = ""
  @Field val art: String? = null
  @Field val duration: Double = 0.0
}

/**
 * Plays music, also when the app is not on the screen. It only ever knows two songs: the one that is on and the one after it, which is
 * loaded ahead so that there is no gap. The queue itself lives in the app, which hears about everything that happens here.
 */
@OptIn(UnstableApi::class)
object Sound {
  /** Tells the app: which song, what happened, and where in the song that was. */
  var tell: ((n: Int, what: String, at: Double) -> Unit)? = null
  var session: MediaSession? = null; private set
  private var player: ExoPlayer? = null
  private val main = Handler(Looper.getMainLooper())
  private val levels = HashMap<Int, Float>()
  private val http = DefaultHttpDataSource.Factory().setUserAgent("Mako").setAllowCrossProtocolRedirects(true)
  private val patience = object : DefaultLoadErrorHandlingPolicy(6) {
    /** When the server says no, asking again does not help. The app asks for a new key instead. */
    override fun getRetryDelayMsFor(i: LoadErrorHandlingPolicy.LoadErrorInfo) = if ((i.exception as? HttpDataSource.InvalidResponseCodeException)?.responseCode in 400..499) C.TIME_UNSET else super.getRetryDelayMsFor(i)
  }
  private val tick = object : Runnable { override fun run() { val p = player ?: return; if (p.isPlaying) say("time"); main.postDelayed(this, 500) } }

  private fun now(p: Player) = p.currentMediaItem?.mediaId?.toIntOrNull() ?: 0
  private fun say(what: String) { player?.let { tell?.invoke(now(it), what, it.currentPosition / 1000.0) } }
  private fun item(s: SongRecord): MediaItem {
    levels[s.n] = s.level
    return MediaItem.Builder().setMediaId(s.n.toString()).setUri(s.url).setMediaMetadata(MediaMetadata.Builder().setTitle(s.title).setArtist(s.artist).setAlbumTitle(s.album).setArtworkUri(s.art?.let(Uri::parse)).setDurationMs((s.duration * 1000).toLong()).setMediaType(MediaMetadata.MEDIA_TYPE_MUSIC).build()).build()
  }

  private fun open(context: Context): ExoPlayer {
    player?.let { return it }; val app = context.applicationContext
    // Files without an index can still be moved about in. A short break in the network is waited out.
    val sources = DefaultMediaSourceFactory(http, DefaultExtractorsFactory().setConstantBitrateSeekingEnabled(true)).setLoadErrorHandlingPolicy(patience)
    val p = ExoPlayer.Builder(app).setMediaSourceFactory(sources).setHandleAudioBecomingNoisy(true).setWakeMode(C.WAKE_MODE_NETWORK)
      .setAudioAttributes(AudioAttributes.Builder().setUsage(C.USAGE_MEDIA).setContentType(C.AUDIO_CONTENT_TYPE_MUSIC).build(), true)
      .setLoadControl(DefaultLoadControl.Builder().setBufferDurationsMs(60_000, 180_000, 700, 1500).build()).build()
    p.addListener(object : Player.Listener {
      private var over = 0
      override fun onIsPlayingChanged(on: Boolean) { if (on) say("playing") else if (!p.playWhenReady) say("paused") }
      override fun onPlayWhenReadyChanged(on: Boolean, reason: Int) { if (!on) say("paused") }
      override fun onPlaybackSuppressionReasonChanged(reason: Int) { if (reason != Player.PLAYBACK_SUPPRESSION_REASON_NONE) say("paused") }
      override fun onPlaybackStateChanged(state: Int) {
        if (state == Player.STATE_BUFFERING && p.playWhenReady) say("waiting")
        if (state == Player.STATE_ENDED && over != now(p)) { over = now(p); say("ended") }
      }
      override fun onMediaItemTransition(item: MediaItem?, reason: Int) {
        p.volume = levels[now(p)] ?: 1f
        if (reason != Player.MEDIA_ITEM_TRANSITION_REASON_AUTO) return
        say("moved"); if (p.currentMediaItemIndex > 0) p.removeMediaItems(0, p.currentMediaItemIndex)
      }
      override fun onPlayerError(e: PlaybackException) { say("failed") }
    })
    val open = app.packageManager.getLaunchIntentForPackage(app.packageName)?.let { PendingIntent.getActivity(app, 0, it.putExtra("music", true), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT) }
    session = MediaSession.Builder(app, Buttons(p)).setId("mako-music").setBitmapLoader(CacheBitmapLoader(DataSourceBitmapLoader.Builder(app).setDataSourceFactory(http).build())).apply { open?.let(::setSessionActivity) }.build()
    player = p; main.post(tick); return p
  }

  /** What the buttons outside of the app do. The next song is up to the queue, so those are passed on. */
  private class Buttons(private val p: Player) : ForwardingPlayer(p) {
    private val more = intArrayOf(Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM, Player.COMMAND_SEEK_TO_PREVIOUS, Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM)
    override fun getAvailableCommands(): Player.Commands = super.getAvailableCommands().buildUpon().addAll(*more).build()
    override fun isCommandAvailable(command: Int) = command in more || super.isCommandAvailable(command)
    override fun seekToNext() { say("next") }
    override fun seekToNextMediaItem() { say("next") }
    override fun seekToPrevious() { say("previous") }
    override fun seekToPreviousMediaItem() { say("previous") }
    override fun play() { if (p.playbackState == Player.STATE_ENDED || p.mediaItemCount == 0) say("play") else super.play() }
    override fun setPlayWhenReady(on: Boolean) { if (on) play() else super.setPlayWhenReady(false) }
    override fun seekTo(ms: Long) { super.seekTo(ms); say("time") }
  }

  fun load(context: Context, now: SongRecord, next: SongRecord?, start: Double, play: Boolean, headers: Map<String, String>) {
    http.setDefaultRequestProperties(headers); val p = open(context); levels.clear()
    p.setMediaItems(listOfNotNull(item(now), next?.let(::item)), 0, (start * 1000).toLong()); p.volume = now.level; p.playWhenReady = play; p.prepare()
    // Keeps Android from ending the app while music plays behind others. It can only be started from the front.
    if (MusicService.here == null) runCatching { context.startService(Intent(context, MusicService::class.java)) }
  }
  fun next(s: SongRecord?) { val p = player ?: return; val at = p.currentMediaItemIndex; if (p.mediaItemCount > at + 1) p.removeMediaItems(at + 1, p.mediaItemCount); s?.let { p.addMediaItem(item(it)) } }
  fun play() { player?.let { if (it.playbackState == Player.STATE_IDLE) it.prepare(); it.play() } }
  fun pause() { player?.pause() }
  fun seek(t: Double) { player?.seekTo((t * 1000).toLong()); say("time") }
  fun gone() = say("gone")
  /** Nothing is left to play: the player goes away, and with it the notification. */
  fun stop(context: Context) {
    main.removeCallbacks(tick); val p = player ?: return; player = null; MusicService.here?.let { s -> session?.let(s::removeSession) }
    session?.release(); session = null; p.release(); levels.clear(); context.stopService(Intent(context, MusicService::class.java))
  }
}

/** Holds the notification with the buttons, and the app awake while there is music. */
@OptIn(UnstableApi::class)
class MusicService : MediaSessionService() {
  companion object { var here: MusicService? = null; /** Set by the app, so that its clocks go on too */ var react: () -> ReactContext? = { null } }
  private var task: Int? = null
  override fun onCreate() {
    super.onCreate(); here = this; Sound.session?.let(::addSession)
    // Without a task like this, React Native stops every timer once another app is in front.
    react()?.let { r -> runCatching { task = HeadlessJsTaskContext.getInstance(r).startTask(HeadlessJsTaskConfig("MakoMusic", Arguments.createMap(), 0, true)) } }
  }
  override fun onGetSession(info: MediaSession.ControllerInfo): MediaSession? = Sound.session
  /** Swiped away: the app is closed, and nothing could choose the next song. */
  override fun onTaskRemoved(intent: Intent?) { Sound.pause(); Sound.gone(); Sound.stop(this); stopSelf() }
  override fun onDestroy() { here = null; task?.let { t -> react()?.let { r -> runCatching { HeadlessJsTaskContext.getInstance(r).finishTask(t) } } }; super.onDestroy() }
}
