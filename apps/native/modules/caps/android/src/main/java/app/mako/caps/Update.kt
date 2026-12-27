package app.mako.caps

import android.content.Context
import android.content.Intent
import android.os.Build
import androidx.core.content.FileProvider
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

/** A provider of its own, so that it does not clash with one from another library. */
class UpdateFiles : FileProvider()

/** Fetches a newer Mako and hands it to Android's installer, which only takes it if it carries the same signature as this one. */
class Update(private val context: Context) {
  private val file = File(File(context.cacheDir, "update"), "Mako.apk")
  @Synchronized fun fetch(url: String, at: (Double) -> Unit) {
    val dir = requireNotNull(file.parentFile); dir.deleteRecursively(); dir.mkdirs()
    val c = URL(url).openConnection() as HttpURLConnection; c.connectTimeout = 10_000; c.readTimeout = 30_000; c.setRequestProperty("User-Agent", "Mako")
    try {
      if (c.responseCode == 404) throw IOException("This release has nothing for this device yet.")
      if (c.responseCode != 200) throw IOException("GitHub could not be reached. Try again later.")
      val size = c.contentLengthLong; var n = 0L; var told = 0
      c.inputStream.use { from -> file.outputStream().use { to ->
        val b = ByteArray(1 shl 16)
        while (true) { val k = from.read(b); if (k < 0) break; to.write(b, 0, k); n += k; val now = if (size > 0) (n * 100 / size).toInt() else 0; if (now > told) { told = now; at(now / 100.0) } }
      } }
      if (size > 0 && n != size) throw IOException("The download stopped too early. Try again.")
    } finally { c.disconnect() }
    if (!right()) { file.delete(); throw IOException("The download is not a newer Mako, so it was not installed.") }
  }
  /** Mako itself, and newer than what is installed. */
  @Suppress("DEPRECATION")
  private fun right(): Boolean {
    val pm = context.packageManager; val new = pm.getPackageArchiveInfo(file.path, 0) ?: return false; val old = pm.getPackageInfo(context.packageName, 0)
    fun code(p: android.content.pm.PackageInfo) = if (Build.VERSION.SDK_INT >= 28) p.longVersionCode else p.versionCode.toLong()
    return new.packageName == context.packageName && code(new) > code(old)
  }
  fun open() {
    if (!file.exists()) throw IOException("The update has to be downloaded first.")
    val uri = FileProvider.getUriForFile(context, "${context.packageName}.update", file)
    context.startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(uri, "application/vnd.android.package-archive").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK))
  }
}
