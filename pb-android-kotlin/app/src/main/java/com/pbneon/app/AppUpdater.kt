package com.pbneon.app

import android.app.Activity
import android.app.AlertDialog
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.view.ViewGroup
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import android.widget.Toast
import androidx.core.content.FileProvider
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.Locale
import java.util.concurrent.atomic.AtomicBoolean

class AppUpdater(private val activity: Activity) {

    companion object {
        private const val VERSION_URL = "https://example.com/version.json"
        private const val UPDATES_DIR = "updates"
        private const val APK_FILENAME = "PBNeon-update.apk"
        private const val TEMP_FILENAME = "PBNeon-update.apk.tmp"
    }

    data class ApkUpdateInfo(
        val versionCode: Int,
        val versionName: String,
        val url: String,
        val sha256: String?,
        val changelog: String?,
        val forceUpdate: Boolean
    )

    private val mainHandler = Handler(Looper.getMainLooper())
    private val checking = AtomicBoolean(false)
    private val downloading = AtomicBoolean(false)
    @Volatile
    private var cancelled = false

    private var activeDialog: AlertDialog? = null
    private var pendingInstallFile: File? = null

    fun cleanupOldApks() {
        Thread {
            try {
                val dir = File(activity.cacheDir, UPDATES_DIR)
                if (dir.exists()) {
                    dir.listFiles()?.forEach { f ->
                        if (f.isFile) f.delete()
                    }
                }
            } catch (_: Exception) {
                // ignore cache cleanup errors
            }
        }.start()
    }

    fun checkForUpdate(manual: Boolean = false) {
        if (activity.isFinishing || activity.isDestroyed) return
        if (!checking.compareAndSet(false, true)) {
            if (manual) {
                Toast.makeText(activity, "Sedang memeriksa pembaruan...", Toast.LENGTH_SHORT).show()
            }
            return
        }

        Thread {
            var info: ApkUpdateInfo? = null
            var errorMsg: String? = null
            var conn: HttpURLConnection? = null
            try {
                val url = URL("$VERSION_URL?t=${System.currentTimeMillis()}")
                conn = (url.openConnection() as HttpURLConnection).apply {
                    requestMethod = "GET"
                    connectTimeout = 8000
                    readTimeout = 10000
                    useCaches = false
                    setRequestProperty("Cache-Control", "no-cache")
                }
                val code = conn.responseCode
                if (code in 200..299) {
                    val body = conn.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
                    info = parseUpdateInfo(body)
                } else {
                    errorMsg = "HTTP $code"
                }
            } catch (e: Exception) {
                errorMsg = e.message ?: "Gagal menghubungi server"
            } finally {
                conn?.disconnect()
                checking.set(false)
            }

            mainHandler.post {
                if (activity.isFinishing || activity.isDestroyed) return@post
                if (info == null) {
                    if (manual && errorMsg != null) {
                        Toast.makeText(activity, "Gagal cek update ($errorMsg)", Toast.LENGTH_SHORT).show()
                    } else if (manual) {
                        Toast.makeText(
                            activity,
                            "Aplikasi sudah versi terbaru (v${BuildConfig.VERSION_NAME})",
                            Toast.LENGTH_SHORT
                        ).show()
                    }
                    return@post
                }

                if (info.versionCode > BuildConfig.VERSION_CODE) {
                    showUpdatePrompt(info)
                } else if (manual) {
                    Toast.makeText(
                        activity,
                        "Aplikasi sudah versi terbaru (v${BuildConfig.VERSION_NAME})",
                        Toast.LENGTH_SHORT
                    ).show()
                }
            }
        }.start()
    }

    private fun parseUpdateInfo(raw: String): ApkUpdateInfo? {
        val root = JSONObject(raw)
        val apkObj = root.optJSONObject("apk") ?: return null
        val versionCode = apkObj.optInt("versionCode", 0)
        val url = apkObj.optString("url", "").trim()
        if (versionCode <= 0 || !url.startsWith("https://")) return null

        val versionName = apkObj.optString("versionName", versionCode.toString()).trim()
        val sha256 = apkObj.optString("sha256", "").trim().takeIf { it.isNotEmpty() }
        val changelog = apkObj.optString("changelog", "").trim().takeIf { it.isNotEmpty() }
        val forceUpdate = apkObj.optBoolean("forceUpdate", false)

        return ApkUpdateInfo(
            versionCode = versionCode,
            versionName = versionName,
            url = url,
            sha256 = sha256,
            changelog = changelog,
            forceUpdate = forceUpdate
        )
    }

    private fun showUpdatePrompt(info: ApkUpdateInfo) {
        if (activity.isFinishing || activity.isDestroyed || downloading.get()) return
        dismissActiveDialog()

        val msg = buildString {
            append("Versi baru tersedia: v${info.versionName} (kode ${info.versionCode}).\n")
            append("Versi terpasang: v${BuildConfig.VERSION_NAME}.\n\n")
            if (!info.changelog.isNullOrBlank()) {
                append("Pembaruan:\n${info.changelog}\n\n")
            }
            append("Cache aset 3D game akan tetap aman dan tidak terhapus.")
        }

        val builder = AlertDialog.Builder(activity)
            .setTitle("Update NEON PLAY Tersedia")
            .setMessage(msg)
            .setCancelable(!info.forceUpdate)
            .setPositiveButton("Update Sekarang") { _, _ ->
                startDownload(info)
            }

        if (!info.forceUpdate) {
            builder.setNegativeButton("Nanti", null)
        }

        activeDialog = builder.create().also { it.show() }
    }

    private fun startDownload(info: ApkUpdateInfo) {
        if (!downloading.compareAndSet(false, true)) return
        cancelled = false
        dismissActiveDialog()

        val pad = (18 * activity.resources.displayMetrics.density).toInt()
        val container = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(pad, pad, pad, pad)
        }
        val statusText = TextView(activity).apply {
            text = "Menghubungkan ke server..."
            textSize = 14f
            setTextColor(Color.parseColor("#CBD5E1"))
            setPadding(0, 0, 0, pad / 2)
        }
        val progressBar = ProgressBar(activity, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 100
            isIndeterminate = true
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            )
        }
        container.addView(statusText)
        container.addView(progressBar)

        val builder = AlertDialog.Builder(activity)
            .setTitle("Mengunduh v${info.versionName}")
            .setView(container)
            .setCancelable(false)
        if (!info.forceUpdate) {
            builder.setNegativeButton("Batal") { _, _ ->
                cancelled = true
            }
        }
        activeDialog = builder.create().also { it.show() }

        Thread {
            val dir = File(activity.cacheDir, UPDATES_DIR).apply { mkdirs() }
            val tmpFile = File(dir, TEMP_FILENAME)
            val finalFile = File(dir, APK_FILENAME)
            if (tmpFile.exists()) tmpFile.delete()

            var conn: HttpURLConnection? = null
            var ok = false
            var errorMsg: String? = null

            try {
                val url = URL(info.url)
                conn = (url.openConnection() as HttpURLConnection).apply {
                    requestMethod = "GET"
                    connectTimeout = 15000
                    readTimeout = 30000
                    instanceFollowRedirects = true
                }
                val code = conn.responseCode
                if (code !in 200..299) {
                    errorMsg = "HTTP $code saat mengunduh APK"
                } else {
                    val total = conn.contentLengthLong
                    val digest = MessageDigest.getInstance("SHA-256")
                    val buf = ByteArray(16 * 1024)
                    var downloaded = 0L
                    var lastUiAt = 0L

                    conn.inputStream.use { input ->
                        FileOutputStream(tmpFile).use { out ->
                            while (true) {
                                if (cancelled) {
                                    errorMsg = "Unduhan dibatalkan"
                                    break
                                }
                                val read = input.read(buf)
                                if (read <= 0) break
                                out.write(buf, 0, read)
                                digest.update(buf, 0, read)
                                downloaded += read

                                val now = System.currentTimeMillis()
                                if (now - lastUiAt >= 120L || downloaded == total) {
                                    lastUiAt = now
                                    val mbDown = downloaded / (1024.0 * 1024.0)
                                    val label = if (total > 0) {
                                        val pct = ((downloaded * 100L) / total).toInt().coerceIn(0, 100)
                                        val mbTotal = total / (1024.0 * 1024.0)
                                        Pair(pct, String.format(Locale.US, "%d%% (%.2f / %.2f MB)", pct, mbDown, mbTotal))
                                    } else {
                                        Pair(-1, String.format(Locale.US, "Terunduh %.2f MB...", mbDown))
                                    }
                                    mainHandler.post {
                                        if (!activity.isFinishing && !activity.isDestroyed) {
                                            if (label.first >= 0) {
                                                progressBar.isIndeterminate = false
                                                progressBar.progress = label.first
                                            }
                                            statusText.text = label.second
                                        }
                                    }
                                }
                            }
                            out.flush()
                        }
                    }

                    if (!cancelled && errorMsg == null) {
                        val actualHash = digest.digest().joinToString("") { "%02x".format(it) }
                        if (!info.sha256.isNullOrBlank() && !actualHash.equals(info.sha256, ignoreCase = true)) {
                            errorMsg = "Verifikasi SHA-256 gagal (file rusak/tidak cocok)"
                        } else {
                            if (finalFile.exists()) finalFile.delete()
                            if (!tmpFile.renameTo(finalFile)) {
                                errorMsg = "Gagal menyimpan file APK"
                            } else {
                                ok = true
                            }
                        }
                    }
                }
            } catch (e: Exception) {
                errorMsg = e.message ?: "Gagal mengunduh update"
            } finally {
                conn?.disconnect()
                if (!ok && tmpFile.exists()) tmpFile.delete()
                downloading.set(false)
            }

            mainHandler.post {
                if (activity.isFinishing || activity.isDestroyed) return@post
                dismissActiveDialog()
                if (ok) {
                    installApk(finalFile)
                } else if (!cancelled) {
                    AlertDialog.Builder(activity)
                        .setTitle("Gagal Mengunduh Update")
                        .setMessage(errorMsg ?: "Terjadi kesalahan saat mengunduh pembaruan.")
                        .setCancelable(!info.forceUpdate)
                        .setPositiveButton("Coba Lagi") { _, _ -> startDownload(info) }
                        .apply {
                            if (!info.forceUpdate) setNegativeButton("Tutup", null)
                        }
                        .create()
                        .also { activeDialog = it; it.show() }
                }
            }
        }.start()
    }

    private fun installApk(apkFile: File) {
        if (!apkFile.exists()) return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !activity.packageManager.canRequestPackageInstalls()) {
            pendingInstallFile = apkFile
            dismissActiveDialog()
            activeDialog = AlertDialog.Builder(activity)
                .setTitle("Izin Instalasi Diperlukan")
                .setMessage(
                    "Aktifkan \"Izinkan dari sumber ini\" agar NEON PLAY dapat memasang pembaruan APK otomatis."
                )
                .setPositiveButton("Buka Pengaturan") { _, _ ->
                    try {
                        val intent = Intent(
                            Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                            Uri.parse("package:${activity.packageName}")
                        )
                        activity.startActivity(intent)
                    } catch (_: Exception) {
                        Toast.makeText(activity, "Buka Pengaturan > Izin Instalasi Apl.", Toast.LENGTH_LONG).show()
                    }
                }
                .setNegativeButton("Nanti", null)
                .create()
                .also { it.show() }
            return
        }

        pendingInstallFile = null
        val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", apkFile)
        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, "application/vnd.android.package-archive")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        try {
            activity.startActivity(intent)
        } catch (e: Exception) {
            Toast.makeText(activity, "Gagal membuka installer: ${e.message}", Toast.LENGTH_LONG).show()
        }
    }

    fun onHostResume() {
        val pending = pendingInstallFile ?: return
        if (!pending.exists()) {
            pendingInstallFile = null
            return
        }
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O || activity.packageManager.canRequestPackageInstalls()) {
            installApk(pending)
        }
    }

    private fun dismissActiveDialog() {
        try {
            activeDialog?.dismiss()
        } catch (_: Exception) {
            // ignore window already detached
        }
        activeDialog = null
    }

    fun destroy() {
        cancelled = true
        dismissActiveDialog()
    }
}
