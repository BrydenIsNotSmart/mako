package app.mako.caps

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.Typeface
import android.graphics.drawable.Drawable
import android.icu.text.DateFormat
import android.os.SystemClock
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import android.text.TextUtils
import android.util.LruCache
import android.view.GestureDetector
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.SoundEffectConstants
import android.view.accessibility.AccessibilityEvent
import android.view.animation.DecelerateInterpolator
import com.bumptech.glide.Glide
import com.bumptech.glide.load.model.GlideUrl
import com.bumptech.glide.load.model.LazyHeaders
import com.bumptech.glide.load.resource.bitmap.CenterCrop
import com.bumptech.glide.load.resource.bitmap.RoundedCorners
import com.bumptech.glide.request.target.CustomTarget
import com.bumptech.glide.request.transition.Transition
import expo.modules.kotlin.AppContext
import expo.modules.kotlin.viewevent.EventDispatcher
import expo.modules.kotlin.views.ExpoView
import java.util.Calendar
import java.util.Date
import java.util.Locale
import java.util.concurrent.Executors
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import org.json.JSONArray
import org.json.JSONObject

private const val HALF = 1800L
private const val BLOCK = 21600L
/** Points per second. */
private const val PPS = 5.4f / 60
private const val PAD = 40f
private const val COL = 186f
private const val ROW = 50f
private const val HEAD = 28f
/** How far ahead of the remote the shows are asked for, and when it is time to ask for more. */
private const val AHEAD = 40
private const val SOON = 16

private class Chan(val id: String, val num: String, val name: String, val quality: String, val genre: String, val guide: Int, val logo: Boolean) { var title: StaticLayout? = null }
private class Show(val start: Long, val stop: Long, val title: String, val sub: String, val genre: String, val tag: String) { var at: String? = null }
/** A stretch of a row: a show, or time with nothing listed. */
private class Piece(val a: Long, val b: Long, val show: Show?)
private class Mark(val target: CustomTarget<Bitmap>) { var picture: Bitmap? = null; var bad = false }

/**
 * The guide on a TV. It is one view that draws all of it and keeps by itself where the remote is: a channel and a moment.
 * With a view for each show, Android moves the remote to whatever is there when a show arrives, scrolls away or is drawn too late, which can be the other end of the page. Here nothing can go away under it.
 * The rules are those of Roku's `guide.bs`.
 */
class GuideView(context: Context, app: AppContext) : ExpoView(context, app) {
  val onNeed by EventDispatcher(); val onSpot by EventDispatcher(); val onPlay by EventDispatcher(); val onInfo by EventDispatcher()

  private val dp = resources.displayMetrics.density; private val font = min(resources.configuration.fontScale, 1.3f)
  private var list: List<Chan> = emptyList(); private var row = 0; private var top = 0
  /** The moment the remote stands at. Up and down keep it. */
  private var t = 0L
  private var now = System.currentTimeMillis() / 1000; private var t0 = now / HALF * HALF; private var t1 = t0
  /** How far the times have slid, in points: where it goes, and where it is on the way there. */
  private var goal = 0f; private var x = 0f; private var from = 0f; private var since = 0L; private val ease = DecelerateInterpolator(1.6f)
  private val blocks = HashMap<Long, List<Show>>(); private val asked = HashSet<Long>()

  private var current = ""; private var favorites = emptySet<String>(); private var recorded = emptySet<String>(); private var horizon = 0L
  private var ink = IntArray(9) { -1 }; private var round = 1f; private var genres: Map<String, Int>? = null
  private var logos = ""; private var headers = emptyMap<String, String>()

  init { setWillNotDraw(false); isFocusable = true; isClickable = true; isLongClickable = true; if (android.os.Build.VERSION.SDK_INT >= 26) defaultFocusHighlightEnabled = false
    setOnClickListener { press() }; setOnLongClickListener { val c = list.getOrNull(row); if (c != null) onInfo(about(c, spot()?.show)); c != null } }

  private fun about(c: Chan, s: Show?): Map<String, Any> = if (s == null) mapOf("ch" to c.id) else mapOf("ch" to c.id, "start" to s.start.toDouble())

  // ---- What the app gives it ----

  private var raw = ""; private var set = ""; private var aim = false; private var pending = false
  fun channels(json: String) {
    if (json == raw) return
    raw = json; val mine = json
    worker.execute {
      val a = JSONArray(json); val l = List(a.length()) { i -> val c = a.getJSONArray(i); Chan(c.getString(0), c.getString(1), c.getString(2), c.getString(3), c.getString(4), c.getInt(5), c.getInt(6) == 1) }
      post { if (raw == mine) arrive(l) }
    }
  }
  /** Another choice of channels starts at the one that plays. The same choice, a little different, stays where it was. */
  private var fresh = true
  fun choice(name: String) { if (name != set) { set = name; fresh = true } }
  private fun arrive(l: List<Chan>) {
    val on = list.getOrNull(row)?.id; list = l
    if (fresh) { fresh = false; home() } else { val i = l.indexOfFirst { it.id == on }; row = (if (i >= 0) i else row).coerceIn(0, max(0, l.size - 1)); moved() }
    take()
  }
  fun current(id: String) { current = id; moved() }
  fun favorites(l: List<String>) { favorites = l.toHashSet(); invalidate() }
  fun recorded(l: List<String>) { recorded = l.toHashSet(); invalidate() }
  fun horizon(at: Double) { horizon = at.toLong(); clock() }
  /** Lifted, raised, chosen, text on that, text, soft text, live, text on that, glass. */
  fun colours(l: List<Double>) { ink = IntArray(l.size) { l[it].toLong().toInt() }; invalidate() }
  fun genres(m: Map<String, Double>?) { genres = m?.mapValues { it.value.toLong().toInt() }; invalidate() }
  fun corners(by: Float) { if (by == round) return; round = by; forget(); invalidate() }
  /** `{}` in the address stands for the channel. */
  fun logos(address: String, h: Map<String, String>) { if (address == logos && h == headers) return; logos = address; headers = h; forget(); invalidate() }
  /** The remote comes to what plays now, as soon as the guide can be seen. */
  fun aim(on: Boolean) { if (on == aim) return; aim = on; pending = on; if (on && list.isNotEmpty()) home(); take() }

  /** Shows of one block of six hours. Channels that were asked for and are not in it did not arrive, and are asked for again. */
  fun put(block: Long, guides: List<Int>, json: String) = worker.execute {
    val o = JSONObject(json); val got = HashMap<Long, List<Show>>()
    for (k in o.keys()) { val a = o.getJSONArray(k); got[key(k.toInt(), block)] = List(a.length()) { i -> val p = a.getJSONArray(i); Show(p.getLong(1), p.getLong(2), p.optString(3), word(p, 4), word(p, 5), when { p.optInt(10) == 1 -> "Live"; p.optInt(10) == 2 -> "Premiere"; p.optInt(8) == 1 -> "New"; else -> "" }) } }
    post {
      if (blocks.size > 12_000) { blocks.clear(); asked.clear() }
      blocks.putAll(got); val lost = guides.map { key(it, block) }.filter { it !in got }
      asked.removeAll(got.keys); if (lost.isNotEmpty()) postDelayed({ asked.removeAll(lost.toSet()); need() }, 2000)
      moved()
    }
  }
  private fun word(a: JSONArray, i: Int) = if (a.isNull(i)) "" else a.optString(i)
  private fun key(guide: Int, block: Long) = guide.toLong() shl 24 or block

  // ---- Shows ----

  private fun px(s: Long) = s * PPS
  private val wide get() = max(100f, width / dp - PAD - COL)
  private fun waiting(c: Chan, a: Long, b: Long): Boolean { if (c.guide == 0) return false; for (n in a / BLOCK..(b - 1) / BLOCK) if (key(c.guide, n) !in blocks) return true; return false }
  /** What a row has between two moments. A few minutes without a show are left out. */
  private fun pieces(c: Chan, a: Long, b: Long): List<Piece> {
    val out = ArrayList<Piece>(); var cur = max(a, t0); var last = 0L
    if (c.guide != 0) for (n in cur / BLOCK..(b - 1) / BLOCK) for (p in blocks[key(c.guide, n)] ?: continue) {
      // A show across two blocks is in both.
      if (p.stop <= cur || p.start >= b || p.start <= last) continue
      val s = max(p.start, if (out.isEmpty()) t0 else cur); last = p.start
      if (s - cur >= 240) out += Piece(cur, s, null)
      out += Piece(s, p.stop, p); cur = p.stop
    }
    if (b - cur >= 240 || out.isEmpty()) out += Piece(cur, max(b, cur + 240), null)
    return out
  }
  /** Enough of the row around the remote to know what is there and next to it. */
  private fun near() = list.getOrNull(row)?.let { pieces(it, t - BLOCK, t + BLOCK) } ?: emptyList()
  private fun at(l: List<Piece>) = l.lastOrNull { it.a <= t } ?: l.firstOrNull()
  private fun spot() = at(near())

  private fun home() { clock(); row = max(0, list.indexOfFirst { it.id == current }); t = now; goal = 0f; x = 0f; since = 0; moved() }
  /** The remote is somewhere else than on what plays now, and that is in the list. */
  private fun away(): Boolean { val c = list.getOrNull(row) ?: return false; if (c.id == current) return spot().let { it != null && (it.a > now || it.b <= now) }; return list.any { it.id == current } }

  /** Something changed that can matter to what is on the screen, or to what is next to the picture. */
  private fun moved(press: Boolean = false) { val fit = max(1, ((height / dp - HEAD) / ROW).toInt()); top = (row - 1).coerceIn(0, max(0, list.size - fit)); need(); if (press) tell() else if (!holding) say(); invalidate() }
  private var told = ""; private var toldAt = 0L; private var holding = false; private val late = Runnable { holding = false; say() }
  /** One press shows at once. While somebody holds the button, the rest of the page waits until they are there. */
  private fun tell() { if (!isFocused) return; val n = SystemClock.uptimeMillis(); val quick = n - toldAt < 260; toldAt = n; removeCallbacks(late); holding = quick; if (quick) postDelayed(late, 180) else say() }
  private fun say() {
    val c = list.getOrNull(row) ?: return; if (!isFocused) return; val p = spot(); val s = p?.show; val k = "${c.id}:${s?.start}:$aim"; if (k == told) return
    told = k; onSpot(about(c, s))
    contentDescription = if (s == null) "${c.name}, nothing listed" else listOf(s.title, s.tag, clock(s), c.name).filter { it.isNotEmpty() }.joinToString(", ")
    sendAccessibilityEvent(AccessibilityEvent.TYPE_VIEW_FOCUSED)
  }

  // ---- Asking for shows ----

  private var way = 1
  /** What is on the screen, and a good way further in the direction somebody goes, is asked for before they get there. */
  private fun need() {
    if (list.isEmpty() || width == 0) return
    val a = max(t0, t0 + ((goal - 60) / PPS).toLong()); val b = max(a + 1, min(max(t1, a + 1), t0 + ((goal + wide * 1.6f) / PPS).toLong()))
    fun lacks(i: Int): Boolean { val c = list[i]; if (c.guide == 0) return false; for (n in a / BLOCK..(b - 1) / BLOCK) { val k = key(c.guide, n); if (k !in blocks && k !in asked) return true }; return false }
    fun some(back: Int, on: Int) = (if (way > 0) row - back..row + on else row - on..row + back).let { max(0, it.first)..min(list.size - 1, it.last) }
    if (some(5, SOON).none { lacks(it) }) return
    val out = HashMap<String, List<Int>>()
    for (n in a / BLOCK..(b - 1) / BLOCK) { val g = LinkedHashSet<Int>(); for (i in some(8, AHEAD)) { val c = list[i]; if (c.guide != 0 && key(c.guide, n) !in blocks && asked.add(key(c.guide, n))) g += c.guide }; if (g.isNotEmpty()) out[n.toString()] = g.toList() }
    if (out.isNotEmpty()) onNeed(mapOf("blocks" to out))
  }

  // ---- The clock ----

  private val tick = object : Runnable { override fun run() { clock(); postDelayed(this, 20_000) } }
  private fun clock() {
    val was = now; val old = t0; now = System.currentTimeMillis() / 1000; t0 = now / HALF * HALF; t1 = max(t0 + 12 * 3600, min(horizon, t0 + 7 * 86400))
    // Somebody who is on what is on now stays there. The times move on underneath the others.
    if (t == was || t < t0) t = now
    if (t0 != old) { val d = px(t0 - old); goal = max(0f, goal - d); x = max(0f, x - d); from = max(0f, from - d) }
    moved()
  }
  override fun onAttachedToWindow() { super.onAttachedToWindow(); removeCallbacks(tick); tick.run() }
  override fun onDetachedFromWindow() { removeCallbacks(tick); removeCallbacks(late); super.onDetachedFromWindow() }
  override fun onSizeChanged(w: Int, h: Int, ow: Int, oh: Int) { super.onSizeChanged(w, h, ow, oh); moved(); take() }
  override fun onVisibilityAggregated(on: Boolean) { super.onVisibilityAggregated(on); if (on) { clock(); take() } }

  // ---- The remote ----

  private fun take() { if (pending && list.isNotEmpty() && width > 0 && isShown) post { if (pending && isShown && (isFocused || requestFocus())) { pending = false; told = ""; say() } } }
  override fun onFocusChanged(on: Boolean, direction: Int, before: Rect?) { super.onFocusChanged(on, direction, before); if (on) { told = ""; say() }; invalidate() }
  private fun press() { val c = list.getOrNull(row) ?: return; val s = spot()?.show; if (s == null || s.start <= now && s.stop > now) onPlay(about(c, null)) else onInfo(about(c, s)) }

  private var back = false
  override fun onKeyDown(code: Int, e: KeyEvent): Boolean {
    if (list.isEmpty()) return super.onKeyDown(code, e)
    val side = when (code) { KeyEvent.KEYCODE_DPAD_UP -> FOCUS_UP; KeyEvent.KEYCODE_DPAD_DOWN -> FOCUS_DOWN; KeyEvent.KEYCODE_DPAD_LEFT -> FOCUS_LEFT; KeyEvent.KEYCODE_DPAD_RIGHT -> FOCUS_RIGHT
      // Done here where Android allows it. The app does the same, a moment later, where it does not.
      KeyEvent.KEYCODE_BACK -> { if (e.repeatCount == 0) back = away(); return back || super.onKeyDown(code, e) }
      else -> return super.onKeyDown(code, e) }
    if (e.hasModifiers(KeyEvent.META_SHIFT_ON or KeyEvent.META_ALT_ON or KeyEvent.META_CTRL_ON)) return super.onKeyDown(code, e)
    if (go(side)) { playSoundEffect(SoundEffectConstants.getContantForFocusDirection(side)); return true }
    // Out of the guide only at the top, and only with a press of its own: holding the button stops at the first channel.
    return !(side == FOCUS_UP && e.repeatCount == 0)
  }
  override fun onKeyUp(code: Int, e: KeyEvent): Boolean { if (code == KeyEvent.KEYCODE_BACK && back) { back = false; if (!e.isCanceled) home(); return true }; return super.onKeyUp(code, e) }

  private fun go(side: Int): Boolean {
    if (side == FOCUS_UP || side == FOCUS_DOWN) { val n = row + if (side == FOCUS_UP) -1 else 1; if (n !in list.indices) return false; way = n - row; row = n; moved(true); return true }
    val l = near(); val s = at(l) ?: return false; val i = l.indexOf(s); val hour = 3600L
    if (side == FOCUS_LEFT) {
      if (s.show == null && t - hour >= s.a) t -= hour
      else if (i > 0) { val p = l[i - 1]; t = if (p.show != null) now.coerceIn(p.a, p.b - 1) else max(p.a, p.b - HALF) }
      else if (s.a > t0) t = s.a - 1
      else return false
    } else {
      val next = if (s.show == null && t + hour < s.b) t + hour else l.getOrNull(i + 1)?.a ?: s.b
      if (next >= t1) return false
      t = next
    }
    slide(); moved(true); return true
  }
  /** Slides only as far as needed to see where the remote is. */
  private fun slide() {
    val s = spot() ?: return; val left = px((if (s.show != null) s.a else max(s.a, t)) - t0); val w = px(s.b - s.a)
    val to = min(if (left < goal) left else if (left + min(w, 170f) > goal + wide) max(0f, left - wide * 0.3f) else goal, max(0f, px(t1 - t0) - wide))
    if (to == goal) return
    from = x; goal = to; since = SystemClock.uptimeMillis()
  }

  // ---- A mouse, or a finger ----

  private val touch by lazy { GestureDetector(context, object : GestureDetector.SimpleOnGestureListener() {
    override fun onDown(e: MotionEvent) = true
    override fun onSingleTapUp(e: MotionEvent): Boolean { if (point(e)) performClick(); return true }
    override fun onLongPress(e: MotionEvent) { if (point(e)) performLongClick() }
  }) }
  private fun point(e: MotionEvent): Boolean {
    val i = top + ((e.y / dp - HEAD) / ROW).toInt(); if (e.y / dp < HEAD || i !in list.indices) return false
    val at = e.x / dp - PAD - COL; val stay = top; row = i; t = if (at < 0) now else t0 + ((at + x) / PPS).toLong(); moved(); top = stay.coerceIn(max(0, row - 3), row); requestFocus(); return true
  }
  @Suppress("ClickableViewAccessibility") override fun onTouchEvent(e: MotionEvent) = touch.onTouchEvent(e)
  override fun onGenericMotionEvent(e: MotionEvent): Boolean {
    if (e.action != MotionEvent.ACTION_SCROLL || !e.isFromSource(InputDevice.SOURCE_CLASS_POINTER)) return super.onGenericMotionEvent(e)
    val v = e.getAxisValue(MotionEvent.AXIS_VSCROLL); if (v != 0f) go(if (v > 0) FOCUS_UP else FOCUS_DOWN); return true
  }

  // ---- Logos ----

  /** The pictures of the channels somebody saw last. */
  private val marks = object : LruCache<String, Mark>(160) { override fun entryRemoved(evicted: Boolean, key: String, old: Mark, new: Mark?) { old.picture = null; if (old !== new) runCatching { Glide.with(context.applicationContext).clear(old.target) } } }
  private fun forget() = marks.evictAll()
  private fun mark(c: Chan): Mark? { if (!c.logo || logos.isEmpty()) return null; return marks.get(c.id) ?: load(c, 0) }
  private fun load(c: Chan, times: Int): Mark {
    val w = (50 * dp).roundToInt(); val h = (32.25f * dp).roundToInt(); lateinit var m: Mark
    m = Mark(object : CustomTarget<Bitmap>(w, h) {
      override fun onResourceReady(b: Bitmap, t: Transition<in Bitmap>?) { m.picture = b; invalidate() }
      override fun onLoadCleared(p: Drawable?) { m.picture = null }
      // One the server still had to make can come too late the first time.
      override fun onLoadFailed(p: Drawable?) { if (times < 2) postDelayed({ if (marks.get(c.id) === m) load(c, times + 1) }, 2500) else { m.bad = true; invalidate() } }
    }); marks.put(c.id, m)
    val url = GlideUrl(logos.replace("{}", c.id), LazyHeaders.Builder().apply { for ((k, v) in headers) setHeader(k, v) }.build())
    Glide.with(context.applicationContext).asBitmap().load(url).transform(CenterCrop(), RoundedCorners(max(1, (7 * round * dp).roundToInt()))).into(m.target); return m
  }

  // ---- Drawing ----

  private val fill = Paint(Paint.ANTI_ALIAS_FLAG); private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }; private val smooth = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
  private fun pen(w: Int, size: Float, space: Float = 0f) = TextPaint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG).apply { typeface = face(context, w); textSize = size * font * dp; letterSpacing = space }
  private val wName = pen(600, 12.5f); private val wNum = pen(400, 11.5f); private val wDay = pen(600, 13f); private val wTick = pen(600, 12.5f); private val wNow = pen(700, 12.5f); private val wFirst = pen(700, 12f)
  private val wOn = pen(700, 13.5f); private val wShow = pen(600, 13.5f); private val wMore = pen(400, 12f); private val wTag = pen(700, 9.5f, 0.3f / 9.5f); private val wNone = pen(400, 12.5f)

  private fun box(c: Canvas, l: Float, t: Float, r: Float, b: Float, q: Float, colour: Int) { fill.color = colour; val m = min(q, min(r - l, b - t) / 2) * dp; c.drawRoundRect(l * dp, t * dp, r * dp, b * dp, m, m, fill) }
  private fun ring(c: Canvas, l: Float, t: Float, r: Float, b: Float, q: Float, w: Float, colour: Int) { line.color = colour; line.strokeWidth = w * dp; val i = w / 2; val m = max(0f, min(q - i, min(r - l, b - t) / 2 - i)) * dp; c.drawRoundRect((l + i) * dp, (t + i) * dp, (r - i) * dp, (b - i) * dp, m, m, line) }
  /** Words around the middle of a line, `y`, cut off where there is no more room. Says how wide they became. */
  private fun words(c: Canvas, s: CharSequence, x: Float, y: Float, room: Float, p: TextPaint, colour: Int): Float {
    if (room <= 0 || s.isEmpty()) return 0f
    p.color = colour; val m = p.fontMetrics; val fits = if (p.measureText(s, 0, s.length) <= room * dp) s else TextUtils.ellipsize(s, p, room * dp, TextUtils.TruncateAt.END)
    c.drawText(fits, 0, fits.length, x * dp, y * dp - (m.ascent + m.descent) / 2, p); return p.measureText(fits, 0, fits.length) / dp
  }
  private fun clock(s: Show) = s.at ?: hm(s.start).also { s.at = it }
  private fun hm(s: Long) = times.getOrPut(s) { if (times.size > 400) times.clear(); clockFace.format(Date(s * 1000)) }
  private val times = HashMap<Long, String>(); private val clockFace = DateFormat.getInstanceForSkeleton("jm", Locale.getDefault()); private val dayFace = DateFormat.getInstanceForSkeleton("EEEMMMd", Locale.getDefault())
  private fun span(s: Long): String { val m = max(1, (s / 60.0).roundToInt()); return if (m < 60) "$m min" else "${m / 60} h${if (m % 60 > 0) " ${m % 60} min" else ""}" }
  private fun midnight(s: Long) = Calendar.getInstance().run { timeInMillis = s * 1000; set(Calendar.HOUR_OF_DAY, 0); set(Calendar.MINUTE, 0); set(Calendar.SECOND, 0); set(Calendar.MILLISECOND, 0); timeInMillis }
  private fun day(s: Long) = when (((midnight(s) - midnight(now)) / 86400000.0).roundToInt()) { 0 -> "Today"; 1 -> "Tomorrow"; else -> dayFace.format(Date(s * 1000)) }

  override fun onDraw(c: Canvas) {
    super.onDraw(c); if (list.isEmpty()) return
    if (since > 0) { val p = (SystemClock.uptimeMillis() - since) / 170f; if (p >= 1) { x = goal; since = 0 } else { x = from + (goal - from) * ease.getInterpolation(max(0f, p)); postInvalidateOnAnimation() } }
    val high = height / dp; val left = PAD + COL; val end = width / dp; val red = left - x + px(now - t0)
    val a = t0 + (x / PPS).toLong(); val b = t0 + ((x + wide) / PPS).toLong()
    // The day, the half hours, and the time it is now.
    words(c, day(t0 + (goal / PPS).toLong() + 600), PAD, 14f, COL - 8, wDay, ink[4])
    c.save(); c.clipRect(left * dp, 0f, end * dp, HEAD * dp)
    var h = a / HALF * HALF; while (h <= b) { /* The red clock hides the half hour it would cover. */ if (abs(px(h - t0) + 38 - max(36f, px(now - t0))) > 68) words(c, hm(h), left - x + px(h - t0) + 10, 14.5f, 200f, wTick, ink[5]); h += HALF }
    val clock = hm(now / 60 * 60); val pill = wNow.measureText(clock) / dp + 18; val pl = max(left - x, red - 34); box(c, pl, 2f, pl + pill, 25f, if (round < 0.3f) 2f else if (round < 1) 9f else 99f, ink[6]); words(c, clock, pl + 9, 13.5f, 200f, wNow, ink[7])
    c.restore()
    c.save(); c.clipRect(0f, HEAD * dp, end * dp, high * dp)
    var i = top; while (i < list.size && (i - top) * ROW + HEAD < high) { side(c, list[i], HEAD + (i - top) * ROW); i++ }
    c.clipRect(left * dp, HEAD * dp, end * dp, high * dp)
    i = top; while (i < list.size && (i - top) * ROW + HEAD < high) { cells(c, list[i], HEAD + (i - top) * ROW, a, b); i++ }
    fill.color = ink[6]; fill.alpha = 140; c.drawRect(red * dp, HEAD * dp, (red + 2) * dp, high * dp, fill)
    if (isFocused) cursor(c, left)
    c.restore()
    // The next logos, a little early.
    for (n in 1..5) { list.getOrNull(if (way > 0) i - 1 + n else top - n)?.let { mark(it) } }
  }
  private fun side(c: Canvas, o: Chan, y: Float) {
    val m = mark(o); val t = y + 8.875f; val r = 7 * round; val picture = m?.picture
    box(c, PAD, t, PAD + 50, t + 32.25f, r, ink[8])
    if (picture != null && !picture.isRecycled) c.drawBitmap(picture, PAD * dp, t * dp, smooth) else if (m == null || m.bad) { val s = initials(o.name); words(c, s, PAD + 25 - wFirst.measureText(s) / dp / 2, y + ROW / 2, 48f, wFirst, ink[5]) }
    if (o.id == current) ring(c, PAD, t, PAD + 50, t + 32.25f, r, 2f, ink[2])
    val l = o.title ?: StaticLayout.Builder.obtain(o.name, 0, o.name.length, wName, (119 * dp).toInt()).setAlignment(Layout.Alignment.ALIGN_NORMAL).setIncludePad(false).setLineSpacing(17 * font * dp - (wName.fontMetrics.descent - wName.fontMetrics.ascent), 1f).setMaxLines(2).setEllipsize(TextUtils.TruncateAt.END).build().also { o.title = it }
    val lines = l.lineCount * 17 * font; val up = y + (ROW - lines - 16 * font) / 2; val gap = 17 * font * dp - (wName.fontMetrics.descent - wName.fontMetrics.ascent)
    wName.color = ink[4]; c.save(); c.translate((PAD + 59) * dp, up * dp + gap / 2); l.draw(c); c.restore()
    val n = if (o.quality.isEmpty()) o.num else "${o.num} ${o.quality}"; val w = words(c, n, PAD + 59, up + lines + 8 * font, 119f, wNum, ink[5]); if (o.id in favorites) words(c, " ♥", PAD + 59 + w, up + lines + 8 * font, 30f, wNum, ink[6])
  }
  private fun cells(c: Canvas, o: Chan, y: Float, a: Long, b: Long) {
    val left = PAD + COL - x; val r = 7 * round; val on = o.id == current; val wait = waiting(o, a, b)
    for (p in pieces(o, a - HALF, b + HALF)) {
      val at = px(p.a - t0); val w = px(p.b - p.a) - 3; if (w < 3 || at + w < x || at > x + wide) continue
      val s = p.show; val air = s != null && s.start <= now && s.stop > now; val white = on && air; val l = left + at; val t = y + 1.5f; val e = y + ROW - 1.5f
      // A stretch without shows goes on beyond the screen, so its corners are not on it.
      box(c, l, t, l + w, e, r, if (white) ink[2] else if (s == null) 0x09ffffff else genres?.let { g -> g[s.genre.ifEmpty { o.genre }] ?: ink[0] } ?: if (air) ink[0] else ink[1])
      if (w <= 34) continue
      // Titles stay in sight while their beginning is off the screen.
      val tuck = if (at < x) max(0f, min(x - at, w - 44)) else 0f; var i = l + 10 + tuck; val stop = l + w - 8
      if (s == null) { if (!wait) words(c, if (o.guide != 0) "Nothing listed" else "No schedule", i, y + ROW / 2, stop - i, wNone, ink[5]); continue }
      val one = y + ROW / 2 - 8; val two = y + ROW / 2 + 9; val main = if (white) ink[3] else ink[4]
      if ("${o.id}:${s.start}" in recorded) { box(c, i, one - 3.5f, i + 7, one + 3.5f, 9f, ink[6]); words(c, s.title, i + 12, one, stop - i - 12, if (air) wOn else wShow, main) } else words(c, s.title, i, one, stop - i, if (air) wOn else wShow, main)
      if (s.tag.isNotEmpty() && w > 92) { val live = s.tag == "Live"; val tag = s.tag.uppercase(); val k = wTag.measureText(tag) / dp; box(c, i, two - 7, i + k + 9, two + 7, 4 * round, if (live) ink[6] else if (white) 0x24000000 else 0x24ffffff); words(c, tag, i + 4.5f, two, k + 2, wTag, if (live) ink[7] else main); i += k + 15 }
      val said = if (air) "${span(s.stop - now)} left" else clock(s); words(c, if (s.sub.isNotEmpty() && w > 190) "$said · ${s.sub}" else said, i, two, stop - i, wMore, if (white) ink[0] else 0xc4ffffff.toInt())
    }
  }
  private fun cursor(c: Canvas, left: Float) {
    val o = list.getOrNull(row) ?: return; val p = spot() ?: return; val y = HEAD + (row - top) * ROW + 1.5f; val h = ROW - 3
    // Of a stretch without shows, only the part that can be seen has a border.
    var l = left - x + px(p.a - t0); var r = l + max(3f, px(p.b - p.a) - 3); if (p.show == null) { l = max(l, left); r = min(r, width / dp - 3) }
    ring(c, l, y, r, y + h, 7 * round, 3f, ink[2]); if (o.id == current && p.show != null && p.show.start <= now && p.show.stop > now) ring(c, l + 3, y + 3, r - 3, y + h - 3, max(0f, 7 * round - 2), 2.5f, ink[3])
  }
  private fun initials(n: String) = first.getOrPut(n) { Regex("[\\p{L}\\p{N}]+").findAll(n).take(2).joinToString("") { it.value.substring(0, it.value.offsetByCodePoints(0, 1)) }.uppercase().ifEmpty { "?" } }
  private val first = HashMap<String, String>()

  companion object {
    private val worker = Executors.newSingleThreadExecutor { Thread(it, "guide").apply { isDaemon = true } }
    private val faces = HashMap<Int, Typeface>()
    private fun face(c: Context, w: Int) = faces.getOrPut(w) { runCatching { Typeface.createFromAsset(c.assets, "fonts/Archivo-$w.ttf") }.getOrDefault(if (w > 500) Typeface.DEFAULT_BOLD else Typeface.DEFAULT) }
  }
}
