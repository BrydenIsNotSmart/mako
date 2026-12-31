package app.mako.caps

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.AudioFormat
import android.media.AudioManager
import android.media.MediaCodecInfo
import android.media.MediaCodecInfo.CodecProfileLevel
import android.media.MediaCodecList
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.Display
import android.view.InputDevice
import android.view.KeyCharacterMap
import android.view.KeyEvent
import android.view.inputmethod.InputMethodManager
import android.view.inspector.WindowInspector
import android.hardware.display.DisplayManager
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.analytics.AnalyticsListener
import com.facebook.react.bridge.ReactContext
import expo.modules.kotlin.functions.Coroutine
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import expo.modules.kotlin.records.Field
import expo.modules.kotlin.records.Record
import expo.modules.video.player.VideoPlayer
import java.util.WeakHashMap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** Remembers what a player only says once. */
@OptIn(UnstableApi::class)
private class Ear : AnalyticsListener {
  var decoder: String? = null; var bandwidth = 0L
  override fun onVideoDecoderInitialized(t: AnalyticsListener.EventTime, name: String, at: Long, took: Long) { decoder = name }
  override fun onBandwidthEstimate(t: AnalyticsListener.EventTime, ms: Int, bytes: Long, estimate: Long) { bandwidth = estimate }
}

class LogoRecord : Record { @Field var address: String = ""; @Field var headers: Map<String, String> = emptyMap() }

/** What this device decodes, and what the TV or receiver behind it accepts. */
class CapsModule : Module() {
  private val update by lazy { Update(context) }
  private val way = lazy { Road() }
  private val road by way
  /** What this one put in place. When the app is loaded again the next one may already be there, and its own stays. */
  private val tell = { n: Int, what: String, at: Double -> sendEvent("sound", mapOf("n" to n, "what" to what, "t" to at)) }
  private val react = { appContext.reactContext as? ReactContext }
  private val ears = WeakHashMap<ExoPlayer, Ear>()
  /** How a player is doing. Counted since it got its present video. */
  @OptIn(UnstableApi::class)
  private fun stats(p: ExoPlayer): Map<String, Any?> {
    val ear = ears.getOrPut(p) { Ear().also { p.addAnalyticsListener(it) } }; val c = p.videoDecoderCounters?.also { it.ensureUpdated() }; val f = p.videoFormat
    return mapOf("dropped" to c?.droppedBufferCount, "frames" to c?.let { it.renderedOutputBufferCount + it.droppedBufferCount }, "decoder" to ear.decoder.takeIf { f != null }, "bandwidth" to (ear.bandwidth / 1000).takeIf { it > 0 }?.toDouble(),
      "width" to f?.width?.takeIf { it > 0 }, "height" to f?.height?.takeIf { it > 0 }, "fps" to f?.frameRate?.takeIf { it > 0 }?.toDouble())
  }
  override fun definition() = ModuleDefinition {
    Name("MakoCaps")
    Events("update", "sound")
    OnCreate { Sound.tell = tell; MusicService.react = react }
    // Asked for here: a moment later there is no context any more.
    OnDestroy {
      val app = appContext.reactContext?.applicationContext; if (way.isInitialized()) road.close()
      if (Sound.tell === tell) { Sound.tell = null; MusicService.react = { null }; Handler(Looper.getMainLooper()).post { if (Sound.tell == null) { app?.let(Sound::stop); Light.stop() } } }
    }
    Function("sounds") { sounds() }
    // Where the remote is, drawn without waiting for JavaScript.
    OnActivityEntersForeground { appContext.currentActivity?.let { if (Light.wanted) Light.start(it) } }
    AsyncFunction("light") { Light.wanted = true; appContext.currentActivity?.let { Light.start(it) } }.runOnQueue(Queues.MAIN)
    AsyncFunction("soundLoad") { now: SongRecord, next: SongRecord?, start: Double, play: Boolean, headers: Map<String, String> -> Sound.load(context, now, next, start, play, headers) }.runOnQueue(Queues.MAIN)
    AsyncFunction("soundNext") { next: SongRecord? -> Sound.next(next) }.runOnQueue(Queues.MAIN)
    AsyncFunction("soundPlay") { Sound.play() }.runOnQueue(Queues.MAIN)
    AsyncFunction("soundPause") { Sound.pause() }.runOnQueue(Queues.MAIN)
    AsyncFunction("soundSeek") { to: Double -> Sound.seek(to) }.runOnQueue(Queues.MAIN)
    View(GuideView::class) {
      Events("onNeed", "onSpot", "onPlay", "onInfo")
      Prop("choice") { v: GuideView, x: String -> v.choice(x) }
      Prop("current") { v: GuideView, x: String -> v.current(x) }
      Prop("favorites") { v: GuideView, x: List<String> -> v.favorites(x) }
      Prop("recorded") { v: GuideView, x: List<String> -> v.recorded(x) }
      Prop("horizon") { v: GuideView, x: Double -> v.horizon(x) }
      Prop("colours") { v: GuideView, x: List<Double> -> v.colours(x) }
      Prop("genres") { v: GuideView, x: Map<String, Double>? -> v.genres(x) }
      Prop("corners") { v: GuideView, x: Float -> v.corners(x) }
      Prop("logos") { v: GuideView, x: LogoRecord -> v.logos(x.address, x.headers) }
      Prop("channels") { v: GuideView, x: String -> v.channels(x) }
      Prop("aim") { v: GuideView, x: Boolean -> v.aim(x) }
      AsyncFunction("put") { v: GuideView, block: Double, guides: List<Int>, json: String -> v.put(block.toLong(), guides, json) }
    }
    // Out of the way, but not closed: closing would end the music.
    AsyncFunction("aside") { appContext.currentActivity?.moveTaskToBack(true) }.runOnQueue(Queues.MAIN)
    AsyncFunction("soundStop") { Sound.stop(context) }.runOnQueue(Queues.MAIN)
    AsyncFunction("fetchUpdate") Coroutine { url: String -> withContext(Dispatchers.IO) { update.fetch(url) { sendEvent("update", mapOf("at" to it)) } } }
    AsyncFunction("openUpdate") { update.open() }.runOnQueue(Queues.MAIN)
    Function("get") { mapOf("video" to video(), "audio" to audio(), "hdr" to hdr(), "surround" to (channels() > 2), "most" to most(), "dolby" to dolby()) }
    Function("road") { to: String -> road.start(to) }
    Function("shift") { to: String -> road.shift(to) }
    // For a phone that is used as the remote.
    AsyncFunction("key") { code: Int -> press(code) }.runOnQueue(Queues.MAIN)
    AsyncFunction("stats") { player: VideoPlayer -> stats(player.player) }.runOnQueue(Queues.MAIN)
    // Android TV answers for apps that are not there with a page saying so. That does not count.
    Function("opens") { url: String -> val i = Intent(Intent.ACTION_VIEW, Uri.parse(url)).addCategory(Intent.CATEGORY_BROWSABLE); context.packageManager.queryIntentActivities(i, PackageManager.MATCH_DEFAULT_ONLY).any { !it.activityInfo.packageName.contains("stub") } }
    Function("turns") { !manager().isVolumeFixed }
    Function("turn") { by: Int -> try { manager().adjustStreamVolume(AudioManager.STREAM_MUSIC, if (by > 0) AudioManager.ADJUST_RAISE else if (by < 0) AudioManager.ADJUST_LOWER else AudioManager.ADJUST_TOGGLE_MUTE, AudioManager.FLAG_SHOW_UI) } catch (_: SecurityException) { } }
  }
  /** Android keeps apps from pressing keys for real, even in themselves. This is the way a keyboard on the screen does it: the key takes its whole usual course through the window in front, which can be a menu. */
  private fun press(code: Int) {
    val main = appContext.currentActivity?.window?.decorView ?: return
    val front = if (Build.VERSION.SDK_INT >= 29) WindowInspector.getGlobalWindowViews().lastOrNull { it.hasWindowFocus() } else null
    val keys = context.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager; val t = SystemClock.uptimeMillis()
    for (action in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP)) keys.dispatchKeyEventFromInputMethod(front ?: main, KeyEvent(t, SystemClock.uptimeMillis(), action, code, 0, 0, KeyCharacterMap.VIRTUAL_KEYBOARD, 0, 0, InputDevice.SOURCE_KEYBOARD or InputDevice.SOURCE_DPAD))
  }
  private fun manager() = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
  private val context: Context get() = requireNotNull(appContext.reactContext)
  private val decoders by lazy { MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.filter { !it.isEncoder } }
  private fun decodes(mime: String) = decoders.any { d -> d.supportedTypes.any { it.equals(mime, true) } }

  private fun video(): List<String> {
    val out = mutableListOf<String>()
    if (decodes("video/avc")) out += "h264"
    if (decodes("video/hevc")) out += "hevc"
    if (decodes("video/av01")) out += "av1"
    if (decodes("video/x-vnd.on2.vp9")) out += "vp9"
    if (decodes("video/mpeg2")) out += "mpeg2video"
    return out
  }
  /** The largest and fastest video of each kind, and whether it may have 10 bits. A decoder that is only a program manages films in HD, but stutters in 4K. */
  private fun most(): Map<String, Map<String, Any>> = listOf(Triple("h264", "video/avc", Int.MAX_VALUE), Triple("hevc", "video/hevc", CodecProfileLevel.HEVCProfileMain10), Triple("av1", "video/av01", CodecProfileLevel.AV1ProfileMain10), Triple("vp9", "video/x-vnd.on2.vp9", CodecProfileLevel.VP9Profile2)).mapNotNull { (name, mime, deep) ->
    val all = decoders.filter { d -> d.supportedTypes.any { it.equals(mime, true) } }
    val chips = all.filter { if (Build.VERSION.SDK_INT >= 29) it.isHardwareAccelerated else !it.name.startsWith("OMX.google.") && !it.name.startsWith("c2.android.") }
    (chips.ifEmpty { all }).mapNotNull { d -> runCatching { limits(d.getCapabilitiesForType(mime), chips.isNotEmpty(), name == "h264", deep) }.getOrNull() }.maxByOrNull { (it["bits"] as Int) * 1e12 + (it["rate"] as Double) }?.let { name to it }
  }.toMap()
  private fun limits(c: MediaCodecInfo.CodecCapabilities, chip: Boolean, common: Boolean, deep: Int): Map<String, Any>? {
    val v = c.videoCapabilities ?: return null
    val (w, h) = listOf(4096 to 2160, 3840 to 2160, 2560 to 1440, 1920 to 1080, 1280 to 720).firstOrNull { (w, h) -> (chip || w <= 1920) && v.isSizeSupported(w, h) } ?: return null
    // Every device plays common video in 60 pictures a second, whatever its list says.
    val fps = listOf(60.0, 50.0, 30.0).firstOrNull { (chip || common || it <= 30) && v.areSizeAndRateSupported(w, h, it) } ?: 30.0
    val hd = if (common && w >= 1920) 1920.0 * 1080 * 60 else 0.0
    return mapOf("width" to w, "height" to h, "rate" to maxOf(w.toDouble() * h * fps, hd), "bits" to if (c.profileLevels.any { it.profile >= deep }) 10 else 8)
  }
  /** Both the decoder and the screen have to know Dolby Vision. */
  @Suppress("DEPRECATION")
  private fun dolby(): Boolean {
    val d = (context.getSystemService(Context.DISPLAY_SERVICE) as DisplayManager).getDisplay(Display.DEFAULT_DISPLAY) ?: return false
    val types = if (Build.VERSION.SDK_INT >= 34) d.mode.supportedHdrTypes else d.hdrCapabilities?.supportedHdrTypes
    return types?.contains(Display.HdrCapabilities.HDR_TYPE_DOLBY_VISION) == true && decoders.any { x -> x.supportedTypes.any { it.equals("video/dolby-vision", true) } && runCatching { x.getCapabilitiesForType("video/dolby-vision").profileLevels.any { it.profile == CodecProfileLevel.DolbyVisionProfileDvheStn } }.getOrDefault(false) }
  }
  private fun outputs() = manager().getDevices(AudioManager.GET_DEVICES_OUTPUTS)
  private fun channels() = outputs().maxOfOrNull { o -> o.channelCounts.maxOrNull() ?: 2 } ?: 2
  private fun audio(): List<String> {
    val passes = outputs().flatMap { it.encodings.toList() }.toSet()
    val out = mutableListOf("aac", "mp3")
    if (decodes("audio/opus")) out += "opus"
    if (decodes("audio/flac")) out += "flac"
    if (decodes("audio/vorbis")) out += "vorbis"
    if (decodes("audio/ac3") || AudioFormat.ENCODING_AC3 in passes) out += "ac3"
    if (decodes("audio/eac3") || AudioFormat.ENCODING_E_AC3 in passes) out += "eac3"
    if (decodes("audio/vnd.dts") || AudioFormat.ENCODING_DTS in passes) out += "dts"
    return out
  }
  /** Files with music that play as they are. */
  private fun sounds(): List<String> = listOfNotNull("mp3", "aac", "adts", "wav", "flac".takeIf { decodes("audio/flac") }, "opus".takeIf { decodes("audio/opus") }, "vorbis".takeIf { decodes("audio/vorbis") }, "alac".takeIf { decodes("audio/alac") })
  @Suppress("DEPRECATION")
  private fun hdr(): Boolean {
    val d = (context.getSystemService(Context.DISPLAY_SERVICE) as DisplayManager).getDisplay(Display.DEFAULT_DISPLAY) ?: return false
    return if (Build.VERSION.SDK_INT >= 34) d.mode.supportedHdrTypes.isNotEmpty() else d.hdrCapabilities?.supportedHdrTypes?.isNotEmpty() == true
  }
}
