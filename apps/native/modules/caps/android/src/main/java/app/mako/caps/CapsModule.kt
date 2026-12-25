package app.mako.caps

import android.content.Context
import android.media.AudioFormat
import android.media.AudioManager
import android.media.MediaCodecInfo.CodecProfileLevel
import android.media.MediaCodecList
import android.os.Build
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
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import expo.modules.video.player.VideoPlayer
import java.util.WeakHashMap

/** Remembers what a player only says once. */
@OptIn(UnstableApi::class)
private class Ear : AnalyticsListener {
  var decoder: String? = null; var bandwidth = 0L
  override fun onVideoDecoderInitialized(t: AnalyticsListener.EventTime, name: String, at: Long, took: Long) { decoder = name }
  override fun onBandwidthEstimate(t: AnalyticsListener.EventTime, ms: Int, bytes: Long, estimate: Long) { bandwidth = estimate }
}

/** What this device decodes, and what the TV or receiver behind it accepts. */
class CapsModule : Module() {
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
    Function("get") { mapOf("video" to video(), "audio" to audio(), "hdr" to hdr(), "surround" to (channels() > 2)) }
    // For a phone that is used as the remote.
    AsyncFunction("key") { code: Int -> press(code) }.runOnQueue(Queues.MAIN)
    AsyncFunction("stats") { player: VideoPlayer -> stats(player.player) }.runOnQueue(Queues.MAIN)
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
    // Most HEVC files at home are 10 bit, so an 8 bit decoder is not enough to promise it.
    if (decoders.any { d -> d.supportedTypes.any { it.equals("video/hevc", true) } && d.getCapabilitiesForType("video/hevc").profileLevels.any { it.profile >= CodecProfileLevel.HEVCProfileMain10 } }) out += "hevc"
    if (decodes("video/av01")) out += "av1"
    if (decodes("video/x-vnd.on2.vp9")) out += "vp9"
    if (decodes("video/mpeg2")) out += "mpeg2video"
    return out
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
  @Suppress("DEPRECATION")
  private fun hdr(): Boolean {
    val d = (context.getSystemService(Context.DISPLAY_SERVICE) as DisplayManager).getDisplay(Display.DEFAULT_DISPLAY) ?: return false
    return if (Build.VERSION.SDK_INT >= 34) d.mode.supportedHdrTypes.isNotEmpty() else d.hdrCapabilities?.supportedHdrTypes?.isNotEmpty() == true
  }
}
