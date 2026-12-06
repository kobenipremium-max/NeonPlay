package com.pbneon.app

import android.content.Context
import android.net.Uri
import android.webkit.WebResourceResponse
import java.io.BufferedInputStream
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger

class AssetDiskCache(context: Context) {

    private val cacheDir = File(context.filesDir, "pb_asset_cache").apply { mkdirs() }
    private val background = Executors.newFixedThreadPool(3) { r ->
        Thread(r, "pb-asset-recheck").apply {
            isDaemon = true
            priority = Thread.MIN_PRIORITY
        }
    }
    private val locks = ConcurrentHashMap<String, Any>()
    private val recheckedAt = ConcurrentHashMap<String, Long>()
    private val writes = AtomicInteger(0)

    @Volatile
    private var userAgent: String = ""

    companion object {
        private val CACHE_HOSTS = setOf(
            "assets.example.com",
            "example.com",
            "pb.example.com"
        )
        private const val CACHE_EPOCH = "2.5.0"
        private const val EPOCH_FILE_NAME = ".cache_epoch"
        private const val ETAG_SUFFIX = ".etag"
        private const val MAX_BYTES = 1536L * 1024L * 1024L
        private const val KEEP_BYTES = 1280L * 1024L * 1024L
        private const val RECHECK_MS = 7L * 24L * 60L * 60L * 1000L
        private const val TRIM_EVERY_WRITES = 250

        private val CACHEABLE_EXTENSIONS = setOf(
            "glb", "gltf", "dds", "ktx2", "png", "jpg", "jpeg", "webp",
            "ogg", "wav", "mp3", "bin", "wasm", "js", "css",
            "woff2", "woff", "ttf", "cur"
        )
        private val BUNDLE_EXTENSIONS = setOf("js", "css", "wasm")
        private val IMMUTABLE_BINARY_EXTENSIONS = setOf(
            "glb", "gltf", "ktx2", "dds", "ogg", "wav", "mp3", "woff2", "ttf", "wasm"
        )
        private val HASHED_ASSET_REGEX = Regex(
            """(?:\.[0-9a-f]{8}|-[A-Za-z0-9_-]{8})\.[a-z0-9]+$""",
            RegexOption.IGNORE_CASE
        )
        private val VOLATILE_PATHS = setOf(
            "/assets/asset-map.json",
            "/assets/maps/index.json",
            "/asset-packs/index.json",
            "/version.json"
        )
    }

    init {
        val epochFile = File(cacheDir, EPOCH_FILE_NAME)
        val currentEpoch = try {
            if (epochFile.exists()) epochFile.readText().trim() else ""
        } catch (_: Exception) {
            ""
        }
        if (currentEpoch != CACHE_EPOCH) {
            clearCache()
        }
    }

    fun setUserAgent(ua: String) {
        userAgent = ua
    }

    private fun extensionOf(path: String): String {
        val dot = path.lastIndexOf('.')
        if (dot < 0 || dot == path.length - 1) return ""
        return path.substring(dot + 1).lowercase(Locale.US)
    }

    private fun isHashed(path: String): Boolean = HASHED_ASSET_REGEX.containsMatchIn(path)

    private fun isVersionedJson(uri: Uri): Boolean =
        extensionOf(uri.path ?: "") == "json" && !uri.getQueryParameter("v").isNullOrBlank()

    private fun isImmutablePath(path: String): Boolean {
        if (path.startsWith("/bundle/") || isHashed(path)) return true
        return IMMUTABLE_BINARY_EXTENSIONS.contains(extensionOf(path))
    }

    fun shouldCache(uri: Uri): Boolean {
        if (!"https".equals(uri.scheme, ignoreCase = true)) return false
        val host = uri.host?.lowercase(Locale.US) ?: return false
        if (!CACHE_HOSTS.contains(host)) return false
        val path = uri.path ?: return false
        if (VOLATILE_PATHS.contains(path)) return false
        if (path.startsWith("/asset-packs/")) return false
        val ext = extensionOf(path)
        if (ext.isEmpty()) return false
        if (path.startsWith("/bundle/")) {
            return BUNDLE_EXTENSIONS.contains(ext)
        }
        if (!path.startsWith("/assets/") && !path.startsWith("/basis/")) return false
        if (ext == "json") return isHashed(path) || !uri.getQueryParameter("v").isNullOrBlank()
        return CACHEABLE_EXTENSIONS.contains(ext)
    }

    fun intercept(urlString: String, requestHeaders: Map<String, String>?): WebResourceResponse? {
        val uri = try {
            Uri.parse(urlString)
        } catch (_: Exception) {
            return null
        }
        if (!shouldCache(uri)) return null

        if (requestHeaders != null) {
            for (k in requestHeaders.keys) {
                if ("range".equals(k, ignoreCase = true)) {
                    return null
                }
            }
        }

        val path = uri.path ?: ""
        val hashed = isHashed(path)
        val versionedJson = isVersionedJson(uri)
        val immutable = isImmutablePath(path) || versionedJson
        val key = sha256(urlString)
        val lock = locks.computeIfAbsent(key) { Any() }
        val mime = guessMime(path)
        val headers = mapOf(
            "Access-Control-Allow-Origin" to "*",
            "Access-Control-Allow-Methods" to "GET, HEAD, OPTIONS",
            "Cache-Control" to if (immutable) "public, max-age=31536000, immutable" else "public, max-age=300"
        )

        val cachedFile = File(cacheDir, key)
        synchronized(lock) {
            if (cachedFile.exists() && cachedFile.length() > 0L) {
                if (!hashed && !versionedJson) {
                    val now = System.currentTimeMillis()
                    val lastCheck = recheckedAt[key] ?: cachedFile.lastModified()
                    if (now - lastCheck >= RECHECK_MS) {
                        recheckedAt[key] = now
                        scheduleRevalidate(urlString, key, cachedFile, lock)
                    }
                }
                return try {
                    WebResourceResponse(mime, null, 200, "OK", headers, BufferedInputStream(FileInputStream(cachedFile), 32 * 1024))
                } catch (_: Exception) {
                    null
                }
            }
        }

        val downloaded = downloadToCache(urlString, key, requestHeaders, lock)
        if (!downloaded || !cachedFile.exists() || cachedFile.length() <= 0L) {
            return null
        }
        return try {
            WebResourceResponse(mime, null, 200, "OK", headers, BufferedInputStream(FileInputStream(cachedFile), 32 * 1024))
        } catch (_: Exception) {
            null
        }
    }

    private fun scheduleRevalidate(urlString: String, key: String, cachedFile: File, lock: Any) {
        background.execute {
            val etagFile = File(cacheDir, "$key$ETAG_SUFFIX")
            val etag = try {
                if (etagFile.exists()) etagFile.readText().trim() else ""
            } catch (_: Exception) {
                ""
            }
            if (etag.isEmpty()) return@execute

            var conn: HttpURLConnection? = null
            try {
                conn = (URL(urlString).openConnection() as HttpURLConnection).apply {
                    connectTimeout = 8_000
                    readTimeout = 20_000
                    instanceFollowRedirects = true
                    requestMethod = "GET"
                    if (userAgent.isNotEmpty()) setRequestProperty("User-Agent", userAgent)
                    setRequestProperty("If-None-Match", etag)
                }
                val status = conn.responseCode
                if (status == HttpURLConnection.HTTP_NOT_MODIFIED) {
                    cachedFile.setLastModified(System.currentTimeMillis())
                    return@execute
                }
                if (status in 200..299) {
                    writeFromConnection(conn, key, cachedFile, lock)
                }
            } catch (_: Exception) {
                // keep existing cached file on background recheck failure
            } finally {
                conn?.disconnect()
            }
        }
    }

    private fun downloadToCache(
        urlString: String,
        key: String,
        requestHeaders: Map<String, String>?,
        lock: Any
    ): Boolean {
        val cachedFile = File(cacheDir, key)
        var conn: HttpURLConnection? = null
        return try {
            conn = (URL(urlString).openConnection() as HttpURLConnection).apply {
                connectTimeout = 10_000
                readTimeout = 30_000
                instanceFollowRedirects = true
                requestMethod = "GET"
                if (userAgent.isNotEmpty()) setRequestProperty("User-Agent", userAgent)
                requestHeaders?.forEach { (k, v) ->
                    if (!k.equals("Range", ignoreCase = true)) {
                        setRequestProperty(k, v)
                    }
                }
            }
            val status = conn.responseCode
            if (status !in 200..299) {
                false
            } else {
                writeFromConnection(conn, key, cachedFile, lock)
            }
        } catch (_: Exception) {
            false
        } finally {
            conn?.disconnect()
        }
    }

    private fun writeFromConnection(
        conn: HttpURLConnection,
        key: String,
        cachedFile: File,
        lock: Any
    ): Boolean {
        val tmpFile = File(cacheDir, "$key.tmp.${Thread.currentThread().id}")
        return try {
            conn.inputStream.use { input ->
                FileOutputStream(tmpFile).use { output ->
                    val buf = ByteArray(64 * 1024)
                    while (true) {
                        val read = input.read(buf)
                        if (read <= 0) break
                        output.write(buf, 0, read)
                    }
                }
            }
            if (tmpFile.length() <= 0L) {
                tmpFile.delete()
                return false
            }
            val newEtag = conn.getHeaderField("ETag")?.trim()
            synchronized(lock) {
                if (cachedFile.exists()) cachedFile.delete()
                if (!tmpFile.renameTo(cachedFile)) {
                    tmpFile.copyTo(cachedFile, overwrite = true)
                    tmpFile.delete()
                }
                if (!newEtag.isNullOrEmpty()) {
                    try {
                        File(cacheDir, "$key$ETAG_SUFFIX").writeText(newEtag)
                    } catch (_: Exception) {
                        // ignore etag write failure
                    }
                }
                recheckedAt[key] = System.currentTimeMillis()
            }
            if (writes.incrementAndGet() % TRIM_EVERY_WRITES == 0) {
                background.execute { trimIfNeeded() }
            }
            true
        } catch (_: Exception) {
            if (tmpFile.exists()) tmpFile.delete()
            false
        }
    }

    private fun trimIfNeeded() {
        val files = cacheDir.listFiles { f ->
            f.isFile && !f.name.contains(".tmp.") && !f.name.endsWith(ETAG_SUFFIX) && f.name != EPOCH_FILE_NAME
        } ?: return
        var total = 0L
        for (f in files) total += f.length()
        if (total <= MAX_BYTES) return

        files.sortBy { it.lastModified() }
        for (f in files) {
            if (total <= KEEP_BYTES) break
            val len = f.length()
            if (f.delete()) {
                total -= len
                File(cacheDir, "${f.name}$ETAG_SUFFIX").delete()
            }
        }
    }

    fun getCachedFileCount(): Int {
        return cacheDir.listFiles { f ->
            f.isFile && !f.name.contains(".tmp.") && !f.name.endsWith(ETAG_SUFFIX) && f.name != EPOCH_FILE_NAME
        }?.size ?: 0
    }

    fun getCacheSizeBytes(): Long {
        val files = cacheDir.listFiles { f ->
            f.isFile && !f.name.contains(".tmp.") && !f.name.endsWith(ETAG_SUFFIX) && f.name != EPOCH_FILE_NAME
        } ?: return 0L
        var total = 0L
        for (f in files) total += f.length()
        return total
    }

    fun clearCache(): Boolean {
        val files = cacheDir.listFiles() ?: return true
        var ok = true
        for (f in files) {
            if (f.name == EPOCH_FILE_NAME) continue
            if (!f.delete()) ok = false
        }
        recheckedAt.clear()
        try {
            File(cacheDir, EPOCH_FILE_NAME).writeText(CACHE_EPOCH)
        } catch (_: Exception) {
            // ignore epoch marker write error
        }
        return ok
    }

    fun shutdown() {
        background.shutdownNow()
    }

    private fun guessMime(path: String): String {
        val dot = path.lastIndexOf('.')
        val ext = if (dot >= 0) path.substring(dot + 1).lowercase(Locale.US) else ""
        return when (ext) {
            "glb" -> "model/gltf-binary"
            "gltf" -> "model/gltf+json"
            "ktx2" -> "image/ktx2"
            "js" -> "application/javascript"
            "css" -> "text/css"
            "json" -> "application/json"
            "wasm" -> "application/wasm"
            "png" -> "image/png"
            "jpg", "jpeg" -> "image/jpeg"
            "webp" -> "image/webp"
            "ogg" -> "audio/ogg"
            "wav" -> "audio/wav"
            "mp3" -> "audio/mpeg"
            "woff2" -> "font/woff2"
            "woff" -> "font/woff"
            "ttf" -> "font/ttf"
            else -> "application/octet-stream"
        }
    }

    private fun sha256(text: String): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(text.toByteArray(Charsets.UTF_8))
        val sb = StringBuilder(digest.size * 2)
        for (b in digest) {
            sb.append(String.format(Locale.US, "%02x", b))
        }
        return sb.toString()
    }
}
