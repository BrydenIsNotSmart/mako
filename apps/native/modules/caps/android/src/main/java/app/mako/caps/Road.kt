package app.mako.caps

import java.io.BufferedInputStream
import java.io.BufferedOutputStream
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.net.HttpURLConnection
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.net.URL
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors

/**
 * The way from the player to the server. The player always asks this phone itself, and each request goes on to
 * the address the server answers on right now. So a video plays on when the phone leaves the Wi-Fi: what was
 * half here is continued from the other address, while the player shows what it has in reserve.
 */
class Road {
  private class Lost : IOException("The server is not reachable from here")
  private val key = UUID.randomUUID().toString()
  private val pool = Executors.newCachedThreadPool { Thread(it, "mako-road").apply { isDaemon = true } }
  private val open = ConcurrentHashMap.newKeySet<HttpURLConnection>()
  private val gate = Object()
  @Volatile private var base = ""
  /** Counts the changes, so that a request notices one that came while it was waiting. */
  @Volatile private var turn = 0
  private var ear: ServerSocket? = null

  /** Where the player finds what lies on the server at `to`. Only streams go this way, and only with the key: other apps on this phone can knock here too. */
  @Synchronized fun start(to: String): String {
    if (base != to) shift(to)
    val s = ear?.takeIf { !it.isClosed } ?: ServerSocket(0, 50, InetAddress.getByName("127.0.0.1")).also { s -> ear = s; pool.execute { while (!s.isClosed) { try { val c = s.accept(); pool.execute { serve(c) } } catch (_: IOException) { if (!s.isClosed) Thread.sleep(50) } } } }
    return "http://127.0.0.1:${s.localPort}/$key"
  }
  /** The network changed. Whatever is on its way over the old one may never arrive and never say so, so it is asked for again. */
  fun shift(to: String) {
    synchronized(gate) { base = to; turn++; gate.notifyAll() }
    val old = open.toList(); pool.execute { old.forEach { runCatching { it.disconnect() } } }
  }

  /** The app is going, or is loaded anew with a road of its own. */
  @Synchronized fun close() { runCatching { ear?.close() }; ear = null; val old = open.toList(); pool.execute { old.forEach { runCatching { it.disconnect() } } } }

  private fun serve(c: Socket) = c.use {
    try {
      c.tcpNoDelay = true; val from = BufferedInputStream(c.getInputStream()); val to = BufferedOutputStream(c.getOutputStream(), 1 shl 16)
      while (true) {
        val first = line(from) ?: return; val head = HashMap<String, String>()
        while (true) { val l = line(from) ?: return; if (l.isEmpty()) break; val i = l.indexOf(':'); if (i > 0) head[l.substring(0, i).trim().lowercase()] = l.substring(i + 1).trim() }
        val (method, path) = first.split(' ').let { (it.getOrNull(0) ?: "") to (it.getOrNull(1) ?: "") }
        if (method != "GET" || !path.startsWith("/$key/api/stream/") && !path.startsWith("/$key/api/music/stream/")) { to.write("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray()); to.flush(); return }
        if (!pass(path.substring(key.length + 1), head["range"], to)) return
      }
    } catch (_: IOException) { /* the player hung up, which it does whenever it has enough */ }
  }
  private fun line(i: InputStream): String? {
    val b = StringBuilder()
    while (true) { val c = i.read(); if (c < 0) return if (b.isEmpty()) null else b.toString(); if (c == '\n'.code) return b.toString().trimEnd('\r'); if (b.length > 16_000) throw IOException("too long"); b.append(c.toChar()) }
  }

  /** Asks until somebody answers, or `until`. */
  private fun ask(path: String, range: String?, until: Long): HttpURLConnection {
    var last: IOException = Lost()
    while (System.currentTimeMillis() < until) {
      val at = turn; val h = URL(base + path).openConnection() as HttpURLConnection
      h.connectTimeout = 4_000; h.readTimeout = 45_000; h.instanceFollowRedirects = true; h.useCaches = false
      h.setRequestProperty("Accept-Encoding", "identity"); if (range != null) h.setRequestProperty("Range", range)
      open += h
      try {
        // A change in between has already hung up on the others, and missed this one.
        if (at != turn) throw Lost()
        val code = h.responseCode
        // What stands between the server and the internet says this while the server itself cannot be reached.
        if (code in 502..504 || code in 520..530) throw IOException("HTTP $code")
        return h
      } catch (e: IOException) { last = e; open -= h; h.disconnect() }
      synchronized(gate) { if (at == turn) gate.wait(500) }
    }
    throw last
  }
  /** Hands one answer to the player. False when the connection to the player is of no more use. */
  private fun pass(path: String, range: String?, to: OutputStream): Boolean {
    var h = try { ask(path, range, System.currentTimeMillis() + PATIENCE) } catch (_: IOException) { to.write("HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray()); to.flush(); return false }
    // A connection that was read to its end can carry the next request too.
    var whole = false
    try {
      val code = h.responseCode; val size = h.getHeaderField("Content-Length")?.toLongOrNull()
      val out = StringBuilder("HTTP/1.1 $code ${h.responseMessage ?: "OK"}\r\n")
      for (n in listOf("Content-Type", "Content-Range", "Accept-Ranges", "Cache-Control", "Last-Modified", "ETag")) h.getHeaderField(n)?.let { out.append("$n: $it\r\n") }
      if (size == null) {
        // Playlists are short, so they are read to the end first. Then half of one never gets to the player.
        val until = System.currentTimeMillis() + PATIENCE; var all: ByteArray? = null
        while (all == null) all = try { (if (h.responseCode >= 400) h.errorStream else h.inputStream)?.readBytes() ?: ByteArray(0) } catch (e: IOException) { open -= h; h.disconnect(); h = ask(path, range, until); if (h.responseCode != code) throw e; null }
        out.append("Content-Length: ${all.size}\r\n\r\n"); to.write(out.toString().toByteArray()); to.write(all); to.flush(); whole = true; return true
      }
      out.append("Content-Length: $size\r\n\r\n"); to.write(out.toString().toByteArray())
      // Where in the file this answer begins and ends, to go on from the middle.
      val begin = h.getHeaderField("Content-Range")?.let { Regex("bytes (\\d+)-").find(it)?.groupValues?.get(1)?.toLong() } ?: 0L
      val tag = h.getHeaderField("Last-Modified"); val buf = ByteArray(1 shl 16); var sent = 0L
      var from: InputStream? = if (code >= 400) h.errorStream else h.inputStream
      while (sent < size) {
        val n = try { from?.read(buf, 0, minOf(buf.size.toLong(), size - sent).toInt()) ?: -1 } catch (_: IOException) { -1 }
        if (n > 0) { to.write(buf, 0, n); sent += n; continue }
        if (code >= 400) return false
        // It broke off. The rest comes from wherever the server is now, as long as it is the same file.
        open -= h; h.disconnect(); to.flush()
        h = ask(path, "bytes=${begin + sent}-${begin + size - 1}", System.currentTimeMillis() + PATIENCE)
        if (h.responseCode != 206 || h.getHeaderField("Last-Modified") != tag) return false
        from = h.inputStream
      }
      to.flush(); whole = true; return true
    } finally { open -= h; if (whole) runCatching { (if (h.responseCode >= 400) h.errorStream else h.inputStream)?.close() } else h.disconnect() }
  }
  private companion object { /** How long a request waits for the server to come back, in milliseconds. */ const val PATIENCE = 40_000L }
}
