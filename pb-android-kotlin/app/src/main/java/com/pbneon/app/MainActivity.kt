package com.pbneon.app

import android.Manifest
import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Color
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.VibrationEffect
import android.os.Vibrator
import android.os.VibratorManager
import android.view.Choreographer
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.WindowManager
import android.webkit.JavascriptInterface
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.ContextCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import org.json.JSONObject
import java.util.Locale

class MainActivity : AppCompatActivity(), SensorEventListener {

    companion object {
        private const val START_URL = "https://example.com/"
        private const val APP_VERSION = "2.10.0"
        private const val PREFS_NAME = "pb_neon_prefs"
        private const val KEY_LAST_VERSION = "last_app_version"
        private const val RAD_TO_DEG = 57.2957795f
    }

    private lateinit var webView: WebView
    private lateinit var assetCache: AssetDiskCache
    private lateinit var appUpdater: AppUpdater
    private val pointerBridge = PointerBridge("https://example.com")
    private lateinit var loadingOverlay: LinearLayout
    private lateinit var loadingText: TextView
    private lateinit var loadingBar: ProgressBar
    private lateinit var errorOverlay: LinearLayout
    private lateinit var errorText: TextView

    private var sensorManager: SensorManager? = null
    private var gyroSensor: Sensor? = null
    private var lastGyroNs: Long = 0L
    private var gyroAccX = 0f
    private var gyroAccY = 0f
    private var gyroAccZ = 0f
    private var gyroAccDt = 0f
    private var gyroFlushQueued = false
    private var pageReady = false
    @Volatile
    private var gyroActive = false

    private var backPressedOnce = false
    private var pendingWebPermissionRequest: PermissionRequest? = null
    private val mainHandler = Handler(Looper.getMainLooper())
    private val micPermissionLauncher = registerForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { granted ->
        val req = pendingWebPermissionRequest
        pendingWebPermissionRequest = null
        if (req != null) {
            try {
                if (granted && req.resources?.contains(PermissionRequest.RESOURCE_AUDIO_CAPTURE) == true) {
                    req.grant(arrayOf(PermissionRequest.RESOURCE_AUDIO_CAPTURE))
                } else {
                    req.deny()
                }
            } catch (_: Exception) {
                // ignore stale WebView request state
            }
        }
    }
    private val gyroFrameCallback = Choreographer.FrameCallback {
        gyroFlushQueued = false
        flushGyroToWebView()
    }

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        applyImmersiveMode()
        requestHighRefreshRate()

        assetCache = AssetDiskCache(this)
        appUpdater = AppUpdater(this)
        appUpdater.cleanupOldApks()
        sensorManager = getSystemService(Context.SENSOR_SERVICE) as? SensorManager
        gyroSensor = sensorManager?.getDefaultSensor(Sensor.TYPE_GYROSCOPE)

        val root = FrameLayout(this).apply {
            setBackgroundColor(Color.parseColor("#0B1120"))
        }

        if ((applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0) {
            WebView.setWebContentsDebuggingEnabled(true)
        }

        webView = WebView(this).apply {
            setBackgroundColor(Color.parseColor("#0B1120"))
            isVerticalScrollBarEnabled = false
            isHorizontalScrollBarEnabled = false
            overScrollMode = View.OVER_SCROLL_NEVER
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                setRendererPriorityPolicy(WebView.RENDERER_PRIORITY_IMPORTANT, false)
            }
        }

        val ws = webView.settings
        ws.javaScriptEnabled = true
        ws.domStorageEnabled = true
        @Suppress("DEPRECATION")
        ws.databaseEnabled = true
        ws.mediaPlaybackRequiresUserGesture = false
        ws.useWideViewPort = true
        ws.loadWithOverviewMode = true
        ws.setSupportZoom(false)
        ws.builtInZoomControls = false
        ws.displayZoomControls = false
        ws.cacheMode = WebSettings.LOAD_DEFAULT
        ws.mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
        assetCache.setUserAgent(ws.userAgentString)

        webView.addJavascriptInterface(PbNativeBridge(), "PbNative")
        pointerBridge.attach(webView)
        webView.webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView?, newProgress: Int) {
                loadingBar.progress = newProgress
                if (newProgress >= 90) {
                    loadingOverlay.visibility = View.GONE
                    pageReady = true
                }
            }

            override fun onPermissionRequest(request: PermissionRequest?) {
                val req = request ?: return
                val host = req.origin?.host?.lowercase(Locale.US) ?: ""
                val isDebuggable = (applicationInfo.flags and android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0
                val originAllowed = host == "example.com" ||
                    host == "match.example.com" ||
                    (isDebuggable && (host == "localhost" || host == "127.0.0.1"))
                val wantsAudio = req.resources?.contains(PermissionRequest.RESOURCE_AUDIO_CAPTURE) == true
                if (!originAllowed || !wantsAudio) {
                    try { req.deny() } catch (_: Exception) {}
                    return
                }
                mainHandler.post {
                    if (isDestroyed || isFinishing) {
                        try { req.deny() } catch (_: Exception) {}
                        return@post
                    }
                    val hasMic = ContextCompat.checkSelfPermission(
                        this@MainActivity,
                        Manifest.permission.RECORD_AUDIO
                    ) == PackageManager.PERMISSION_GRANTED
                    if (hasMic) {
                        try { req.grant(arrayOf(PermissionRequest.RESOURCE_AUDIO_CAPTURE)) } catch (_: Exception) {}
                    } else {
                        try { pendingWebPermissionRequest?.deny() } catch (_: Exception) {}
                        pendingWebPermissionRequest = req
                        micPermissionLauncher.launch(Manifest.permission.RECORD_AUDIO)
                    }
                }
            }

            override fun onPermissionRequestCanceled(request: PermissionRequest?) {
                if (pendingWebPermissionRequest == request) {
                    pendingWebPermissionRequest = null
                }
            }
        }
        webView.webViewClient = object : WebViewClient() {
            override fun shouldInterceptRequest(view: WebView?, request: WebResourceRequest?): WebResourceResponse? {
                val req = request ?: return null
                if (!"GET".equals(req.method, ignoreCase = true)) return null
                return assetCache.intercept(req.url.toString(), req.requestHeaders)
            }

            override fun onPageStarted(view: WebView?, url: String?, favicon: android.graphics.Bitmap?) {
                pointerBridge.pageStarted()
            }

            override fun onPageFinished(view: WebView?, url: String?) {
                loadingOverlay.visibility = View.GONE
                errorOverlay.visibility = View.GONE
                pageReady = true
                applyImmersiveMode()
                if (view != null) pointerBridge.pageFinished(view, url)
            }

            override fun onReceivedError(
                view: WebView?,
                request: WebResourceRequest?,
                error: WebResourceError?
            ) {
                if (request?.isForMainFrame == true) {
                    loadingOverlay.visibility = View.GONE
                    errorOverlay.visibility = View.VISIBLE
                    val desc = error?.description?.toString() ?: "Gagal terhubung ke server."
                    errorText.text = "Tidak dapat memuat $START_URL\n($desc)"
                }
            }

            override fun onRenderProcessGone(
                view: WebView?,
                detail: RenderProcessGoneDetail?
            ): Boolean {
                pageReady = false
                loadingOverlay.visibility = View.VISIBLE
                errorOverlay.visibility = View.GONE
                webView.loadUrl(START_URL)
                return true
            }
        }

        root.addView(
            webView,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )

        buildLoadingOverlay(root)
        buildErrorOverlay(root)
        setContentView(root)

        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                if (backPressedOnce) {
                    finish()
                    return
                }
                backPressedOnce = true
                Toast.makeText(
                    this@MainActivity,
                    "Tekan sekali lagi untuk keluar NEON PLAY",
                    Toast.LENGTH_SHORT
                ).show()
                mainHandler.postDelayed({ backPressedOnce = false }, 2000)
            }
        })

        webView.loadUrl(START_URL, mapOf("Cache-Control" to "no-cache", "Pragma" to "no-cache"))

        val prefs = getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val prevVer = prefs.getString(KEY_LAST_VERSION, null)
        if (prevVer != APP_VERSION) {
            webView.clearCache(false)
            prefs.edit().putString(KEY_LAST_VERSION, APP_VERSION).apply()
        }

        webView.postDelayed({ appUpdater.checkForUpdate(manual = false) }, 2500L)
    }

    private fun syncGyroRegistration() {
        sensorManager?.unregisterListener(this)
        if (gyroActive) {
            gyroSensor?.let { s ->
                sensorManager?.registerListener(this, s, SensorManager.SENSOR_DELAY_GAME)
            }
        }
    }

    override fun onResume() {
        super.onResume()
        requestHighRefreshRate()
        appUpdater.onHostResume()
        lastGyroNs = 0L
        gyroAccX = 0f
        gyroAccY = 0f
        gyroAccZ = 0f
        gyroAccDt = 0f
        syncGyroRegistration()
    }

    override fun onPause() {
        sensorManager?.unregisterListener(this)
        try {
            android.webkit.CookieManager.getInstance().flush()
        } catch (_: Exception) {
            // ignore cookie flush error
        }
        super.onPause()
    }

    override fun onSensorChanged(event: SensorEvent) {
        if (event.sensor.type != Sensor.TYPE_GYROSCOPE || !gyroActive || !pageReady) return
        val ts = event.timestamp
        if (lastGyroNs == 0L) {
            lastGyroNs = ts
            return
        }
        val dt = ((ts - lastGyroNs) / 1_000_000_000.0f).coerceIn(0.001f, 0.05f)
        lastGyroNs = ts

        val wxDeg = event.values[0] * RAD_TO_DEG
        val wyDeg = event.values[1] * RAD_TO_DEG
        val wzDeg = event.values[2] * RAD_TO_DEG

        // Accumulate angle displacement weighted by dt, flush once per VSync via Choreographer
        gyroAccX += wxDeg * dt
        gyroAccY += wyDeg * dt
        gyroAccZ += wzDeg * dt
        gyroAccDt += dt

        if (!gyroFlushQueued) {
            gyroFlushQueued = true
            Choreographer.getInstance().postFrameCallback(gyroFrameCallback)
        }
    }

    private fun flushGyroToWebView() {
        if (!gyroActive || !pageReady || gyroAccDt <= 0f) return
        val totalDt = gyroAccDt.coerceIn(0.001f, 0.05f)
        val avgX = gyroAccX / totalDt
        val avgY = gyroAccY / totalDt
        val avgZ = gyroAccZ / totalDt
        val mag = kotlin.math.abs(gyroAccX) + kotlin.math.abs(gyroAccY) + kotlin.math.abs(gyroAccZ)
        gyroAccX = 0f
        gyroAccY = 0f
        gyroAccZ = 0f
        gyroAccDt = 0f
        if (mag < 0.015f) return

        if (pointerBridge.sendGyro(avgX, avgY, avgZ, totalDt)) return

        val js = String.format(
            Locale.US,
            "window.__pbNativeGyro&&window.__pbNativeGyro(%.3f,%.3f,%.3f,%.4f)",
            avgX, avgY, avgZ, totalDt
        )
        webView.evaluateJavascript(js, null)
    }

    override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) {
        // no-op
    }

    private fun buildLoadingOverlay(parent: FrameLayout) {
        loadingOverlay = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setBackgroundColor(Color.parseColor("#0B1120"))
            setPadding(48, 32, 48, 32)
        }

        val title = TextView(this).apply {
            text = "NEON PLAY Mobile v$APP_VERSION"
            textSize = 24f
            setTextColor(Color.parseColor("#F8FAFC"))
            gravity = Gravity.CENTER
        }
        loadingOverlay.addView(title)

        loadingText = TextView(this).apply {
            text = "Menyiapkan client..."
            textSize = 14f
            setTextColor(Color.parseColor("#94A3B8"))
            gravity = Gravity.CENTER
            setPadding(0, 12, 0, 20)
        }
        loadingOverlay.addView(loadingText)

        Thread {
            val cacheCount = assetCache.getCachedFileCount()
            val cacheMb = assetCache.getCacheSizeBytes() / (1024.0 * 1024.0)
            mainHandler.post {
                if (!isDestroyed && loadingOverlay.visibility == View.VISIBLE) {
                    loadingText.text = String.format(
                        Locale.US,
                        "Menyiapkan client...\nCache HP aktif: %d file (%.1f MB)",
                        cacheCount,
                        cacheMb
                    )
                }
            }
        }.start()

        loadingBar = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 100
            progress = 10
        }
        val barLp = LinearLayout.LayoutParams(420, LinearLayout.LayoutParams.WRAP_CONTENT)
        loadingOverlay.addView(loadingBar, barLp)

        parent.addView(
            loadingOverlay,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )
    }

    private fun buildErrorOverlay(parent: FrameLayout) {
        errorOverlay = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setBackgroundColor(Color.parseColor("#0B1120"))
            visibility = View.GONE
            setPadding(48, 32, 48, 32)
        }

        val title = TextView(this).apply {
            text = "Koneksi Terputus"
            textSize = 22f
            setTextColor(Color.parseColor("#F87171"))
            gravity = Gravity.CENTER
        }
        errorOverlay.addView(title)

        errorText = TextView(this).apply {
            text = "Periksa koneksi internet Anda."
            textSize = 15f
            setTextColor(Color.parseColor("#CBD5E1"))
            gravity = Gravity.CENTER
            setPadding(0, 12, 0, 22)
        }
        errorOverlay.addView(errorText)

        val retryBtn = Button(this).apply {
            text = "Coba Muat Ulang"
            setTextColor(Color.WHITE)
            setBackgroundColor(Color.parseColor("#0891B2"))
            setPadding(36, 18, 36, 18)
            setOnClickListener {
                errorOverlay.visibility = View.GONE
                loadingOverlay.visibility = View.VISIBLE
                webView.loadUrl(START_URL, mapOf("Cache-Control" to "no-cache", "Pragma" to "no-cache"))
            }
        }
        errorOverlay.addView(retryBtn)

        parent.addView(
            errorOverlay,
            FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        )
    }

    private fun requestHighRefreshRate() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return
        try {
            val disp = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                display
            } else {
                @Suppress("DEPRECATION")
                windowManager.defaultDisplay
            } ?: return
            val cur = disp.mode ?: return
            val best = disp.supportedModes
                .filter { it.physicalWidth == cur.physicalWidth && it.physicalHeight == cur.physicalHeight }
                .maxByOrNull { it.refreshRate } ?: return
            if (best.modeId != cur.modeId) {
                val lp = window.attributes
                lp.preferredDisplayModeId = best.modeId
                window.attributes = lp
            }
        } catch (_: Exception) {
            // ignore unsupported display mode query
        }
    }

    private fun applyImmersiveMode() {
        WindowCompat.setDecorFitsSystemWindows(window, false)
        val controller = WindowCompat.getInsetsController(window, window.decorView)
        controller.systemBarsBehavior =
            WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        controller.hide(WindowInsetsCompat.Type.systemBars())
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) {
            applyImmersiveMode()
        }
    }

    override fun onPointerCaptureChanged(hasCapture: Boolean) {
        super.onPointerCaptureChanged(hasCapture)
        pointerBridge.captureChanged(hasCapture)
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (pointerBridge.onKey(event)) return true
        return super.dispatchKeyEvent(event)
    }

    override fun onDestroy() {
        try { pendingWebPermissionRequest?.deny() } catch (_: Exception) {}
        pendingWebPermissionRequest = null
        sensorManager?.unregisterListener(this)
        Choreographer.getInstance().removeFrameCallback(gyroFrameCallback)
        mainHandler.removeCallbacksAndMessages(null)
        appUpdater.destroy()
        pointerBridge.destroy()
        assetCache.shutdown()
        webView.destroy()
        super.onDestroy()
    }

    inner class PbNativeBridge {
        @JavascriptInterface
        fun getVersion(): String = APP_VERSION

        @JavascriptInterface
        fun getApkVersionCode(): Int = BuildConfig.VERSION_CODE

        @JavascriptInterface
        fun checkAppUpdate() {
            mainHandler.post { appUpdater.checkForUpdate(manual = true) }
        }

        @JavascriptInterface
        fun getCacheInfo(): String {
            return JSONObject().apply {
                put("files", assetCache.getCachedFileCount())
                put("bytes", assetCache.getCacheSizeBytes())
            }.toString()
        }

        @JavascriptInterface
        fun hasNativeGyro(): Boolean = gyroSensor != null

        @JavascriptInterface
        fun setGyroActive(active: Boolean) {
            if (gyroActive == active) return
            gyroActive = active
            mainHandler.post {
                lastGyroNs = 0L
                gyroAccX = 0f
                gyroAccY = 0f
                gyroAccZ = 0f
                gyroAccDt = 0f
                syncGyroRegistration()
            }
        }

        @JavascriptInterface
        fun clearCache(): Boolean {
            val diskOk = assetCache.clearCache()
            mainHandler.post {
                try {
                    webView.clearCache(true)
                } catch (_: Exception) {
                    // ignore WebView clear error
                }
            }
            return diskOk
        }

        @JavascriptInterface
        fun vibrate(ms: Long) {
            val dur = ms.coerceIn(5L, 250L)
            try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                    val vm = getSystemService(Context.VIBRATOR_MANAGER_SERVICE) as VibratorManager
                    vm.defaultVibrator.vibrate(
                        VibrationEffect.createOneShot(dur, VibrationEffect.DEFAULT_AMPLITUDE)
                    )
                } else {
                    @Suppress("DEPRECATION")
                    val v = getSystemService(Context.VIBRATOR_SERVICE) as Vibrator
                    v.vibrate(VibrationEffect.createOneShot(dur, VibrationEffect.DEFAULT_AMPLITUDE))
                }
            } catch (_: Exception) {
                // ignore devices without vibrator
            }
        }
    }
}
