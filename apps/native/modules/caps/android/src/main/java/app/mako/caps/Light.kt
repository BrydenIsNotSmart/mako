package app.mako.caps

import android.app.Activity
import android.graphics.Canvas
import android.graphics.ColorFilter
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.Rect
import android.graphics.drawable.Drawable
import android.view.FocusFinder
import android.view.KeyEvent
import android.view.SoundEffectConstants
import android.view.View
import android.view.ViewGroup
import android.view.ViewTreeObserver
import android.widget.ScrollView
import com.facebook.react.uimanager.BackgroundStyleApplicator
import java.lang.ref.WeakReference
import kotlin.math.abs

/** How something looks with the remote on it, as the app wrote it on the view: `tap;grow;ring;corners;colour;inner colour;fill`. `ring` is 0 for none of its own, 1 for one around it, 2 for one inside it, which is a cell of the guide. */
private class Look(s: String) {
  private val p = s.split(';')
  private fun colour(i: Int) = p.getOrNull(i)?.toDoubleOrNull()?.toLong()?.toInt()
  val grow = p.getOrNull(1)?.toFloatOrNull() ?: 1f; val ring = p.getOrNull(2)?.toIntOrNull() ?: 0; val r = p.getOrNull(3)?.toFloatOrNull() ?: 0f
  val ink = colour(4) ?: -1; val inner = colour(5); val fill = colour(6)
}
/** The border around what the remote is on. It draws outside of its bounds, which the app's views allow. */
private class Halo(private val out: Float, private val r: Float, private val ink: Int, private val inner: Int?, private val dp: Float) : Drawable() {
  private val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
  /** A border `w` wide whose outer edge is `at` inside of the bounds. */
  private fun border(c: Canvas, at: Float, w: Float, r: Float, colour: Int) {
    val i = at + w / 2; paint.strokeWidth = w; paint.color = colour
    val l = bounds.left + i; val t = bounds.top + i; val e = bounds.right - i; val b = bounds.bottom - i; val q = minOf(maxOf(0f, r - w / 2), (e - l) / 2, (b - t) / 2)
    c.drawRoundRect(l, t, e, b, q, q, paint)
  }
  override fun draw(canvas: Canvas) { border(canvas, -out, 3 * dp, r, ink); if (inner != null) border(canvas, 3 * dp - out, 2.5f * dp, maxOf(0f, r - 2 * dp), inner) }
  override fun setAlpha(alpha: Int) {}
  override fun setColorFilter(filter: ColorFilter?) {}
  @Deprecated("Deprecated in Java") override fun getOpacity() = PixelFormat.TRANSLUCENT
}

/**
 * Shows where the remote is, on a TV. JavaScript hears about it a moment later than the screen moves, and much later while it is busy drawing rows. So the border is put on here, in the same frame as the focus and the scrolling.
 * It also goes up and down in lists, because Android looks for the next thing on its own terms: in the guide it would leave the time somebody is at, and where rows are not drawn yet it would leave the list.
 */
object Light : ViewTreeObserver.OnGlobalFocusChangeListener, ViewTreeObserver.OnPreDrawListener, View.OnKeyListener {
  private var root = WeakReference<View>(null)
  private var on: View? = null; private var said = ""; private var ringed: View? = null; private var halo: Halo? = null; private var filled: Int? = null; private var before: Int? = null
  /** Where now is in the guide, and the column somebody goes up and down in, both in points from its beginning. `landed` is where this put the remote last. */
  private var now = 0f; private var column = 0f; private var landed: View? = null

  /** Only the app for TVs asks for it. */
  var wanted = false
  fun start(a: Activity) {
    val v = a.window.decorView; if (root.get() === v) return
    stop()
    root = WeakReference(v); v.viewTreeObserver.addOnGlobalFocusChangeListener(this); v.viewTreeObserver.addOnPreDrawListener(this); onGlobalFocusChanged(null, v.findFocus())
  }
  /** Lets go of the screen it was on, which would stay in memory otherwise. */
  fun stop() {
    root.get()?.viewTreeObserver?.let { if (it.isAlive) { it.removeOnGlobalFocusChangeListener(this); it.removeOnPreDrawListener(this) } }
    off(); landed = null; root = WeakReference(null)
  }
  fun nowAt(x: Float) { if (x != now) { now = x; landed = null } }

  private fun note(v: View?) = v?.getTag(com.facebook.react.R.id.view_tag_native_id) as? String
  private fun tap(v: View?) = note(v)?.takeIf { it.startsWith("tap;") }

  override fun onGlobalFocusChanged(old: View?, new: View?) { off(); val s = tap(new) ?: return; on = new; new!!.setOnKeyListener(this); put(new, s) }
  /** The app can change its mind about the look, or the size, of what has the remote. */
  override fun onPreDraw(): Boolean {
    val v = on ?: return true
    val s = tap(v); if (s != null && s != said) { clear(); put(v, s) }
    val r = ringed; val h = halo; if (r != null && h != null && (h.bounds.width() != r.width || h.bounds.height() != r.height)) h.setBounds(0, 0, r.width, r.height)
    return true
  }
  private fun put(v: View, s: String) {
    val look = Look(s); val dp = v.resources.displayMetrics.density; said = s
    if (look.grow != 1f) { v.scaleX = look.grow; v.scaleY = look.grow }
    look.fill?.let { before = BackgroundStyleApplicator.getBackgroundColor(v); filled = it; BackgroundStyleApplicator.setBackgroundColor(v, it) }
    // The border is around the whole of it, or around the picture in it.
    val at = if (look.ring > 0) v else inside(v, 4); at ?: return
    val r = if (look.ring > 0) look.r else note(at)!!.substring(5).toFloatOrNull() ?: 0f
    halo = Halo(if (look.ring == 2) 0f else 5 * dp, if (look.ring == 2) r * dp else if (r > 90) 9999f else (r + 5) * dp, look.ink, look.inner, dp).also { it.setBounds(0, 0, at.width, at.height); at.overlay.add(it) }; ringed = at
  }
  private fun inside(v: View, deep: Int): View? {
    if (v !is ViewGroup) return null
    for (i in 0 until v.childCount) { val c = v.getChildAt(i); if (note(c)?.startsWith("ring;") == true) return c; if (deep > 1) inside(c, deep - 1)?.let { return it } }
    return null
  }
  private fun clear() {
    halo?.let { ringed?.overlay?.remove(it) }; halo = null; ringed = null
    val v = on; val f = filled; if (v != null) { if (v.scaleX != 1f) { v.scaleX = 1f; v.scaleY = 1f }; if (f != null && BackgroundStyleApplicator.getBackgroundColor(v) == f) BackgroundStyleApplicator.setBackgroundColor(v, before) }
    filled = null; before = null
  }
  private fun off() { clear(); on?.setOnKeyListener(null); on = null; said = "" }

  override fun onKey(v: View, code: Int, e: KeyEvent): Boolean {
    if (e.action != KeyEvent.ACTION_DOWN || e.hasModifiers(KeyEvent.META_SHIFT_ON or KeyEvent.META_ALT_ON or KeyEvent.META_CTRL_ON)) return false
    val d = when (code) { KeyEvent.KEYCODE_DPAD_UP -> -1; KeyEvent.KEYCODE_DPAD_DOWN -> 1; else -> return false }
    var up = v.parent; while (up is View && !(up is ScrollView && note(up) == "list")) up = up.parent
    val list = up as? ScrollView ?: return false; val page = list.getChildAt(0) as? ViewGroup ?: return false
    return if (Look(said).ring == 2) row(page, v, d) else next(list, page, v, d)
  }
  private fun top(page: ViewGroup, v: View) = Rect().also { v.getDrawingRect(it); page.offsetDescendantRectToMyCoords(v, it) }
  private fun go(v: View, d: Int): Boolean { val way = if (d > 0) View.FOCUS_DOWN else View.FOCUS_UP; if (!v.requestFocus(way)) return false; v.playSoundEffect(SoundEffectConstants.getContantForFocusDirection(way)); return true }

  /** Up or down in a list. What is there but not drawn yet is waited for, or a quick hand ends up at the top of the page. */
  private fun next(list: ScrollView, page: ViewGroup, v: View, d: Int): Boolean {
    val to = FocusFinder.getInstance().findNextFocus(list, v, if (d > 0) View.FOCUS_DOWN else View.FOCUS_UP)
    if (to != null && to !== v && to !== list) return go(to, d)
    val at = top(page, v); return (if (d > 0) page.height - at.bottom else at.top) > at.height() + 60 * v.resources.displayMetrics.density
  }
  /** Up or down in the guide: to what is on at the same time on the next channel. */
  private fun row(page: ViewGroup, v: View, d: Int): Boolean {
    val dp = v.resources.displayMetrics.density; var mine: View = v; while (mine.parent !== page) mine = mine.parent as? View ?: return false
    // After going sideways the column is now, or what is on first after it.
    if (v !== landed) column = (now * dp).coerceIn(v.left.toFloat(), maxOf(v.left, v.right - 1).toFloat())
    val at = top(page, v); var i = page.indexOfChild(mine) + d
    while (i in 0 until page.childCount) {
      val cells = ArrayList<View>(); (page.getChildAt(i) as? ViewGroup)?.let { gather(it, cells) }; i += d
      if (cells.isEmpty()) continue
      if (abs(top(page, cells[0]).top - at.top) > at.height() * 1.6f) return true // the rows in between are still on their way
      val to = cells.minBy { if (column < it.left) it.left - column else if (column >= it.right) column - it.right + 1 else 0f }
      if (go(to, d)) landed = to
      return true
    }
    return (if (d > 0) page.height - at.bottom else at.top) > at.height() * 1.6f
  }
  private fun gather(g: ViewGroup, into: ArrayList<View>) { for (i in 0 until g.childCount) { val c = g.getChildAt(i); if (c.isFocusable && tap(c) != null) into.add(c) else if (c is ViewGroup) gather(c, into) } }
}
