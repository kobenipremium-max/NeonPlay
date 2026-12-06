package com.pbneon.app

import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.view.Choreographer
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.webkit.WebMessage
import android.webkit.WebMessagePort
import android.webkit.WebView
import java.util.Locale

/**
 * Captures hardware mouse deltas on Android (OTG / DeX / Chromebook) and flushes
 * accumulated motion once per VSync frame via Choreographer + WebMessagePort.
 */
class PointerBridge(private val origin: String) {

    private val main = Handler(Looper.getMainLooper())
    private var web: WebView? = null
    private var port: WebMessagePort? = null
    private var dx = 0f
    private var dy = 0f
    private var flushQueued = false
    private var escapeHeld = false

    private val flushOnFrame = Choreographer.FrameCallback {
        flushQueued = false
        flush()
    }

    fun attach(webView: WebView) {
        web = webView
        port = null
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            webView.setOnCapturedPointerListener { _, event ->
                onCaptured(event)
            }
        }
    }

    fun pageStarted() {
        closePort()
        dx = 0f
        dy = 0f
        flushQueued = false
        escapeHeld = false
    }

    fun pageFinished(view: WebView, url: String?) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M || url == null || !url.startsWith(origin)) {
            return
        }
        closePort()
        try {
            val channel = view.createWebMessageChannel()
            val local = channel[0]
            val remote = channel[1]
            local.setWebMessageCallback(object : WebMessagePort.WebMessageCallback() {
                override fun onMessage(port: WebMessagePort, message: WebMessage) {
                    val data = message.data ?: return
                    when (data) {
                        "lock" -> lock()
                        "unlock" -> unlock()
                    }
                }
            }, main)
            port = local
            view.postWebMessage(WebMessage("pbmb-pointer", arrayOf(remote)), Uri.parse(origin))
        } catch (_: Exception) {
            // ignore if WebMessageChannel is unavailable
        }
    }

    fun captureChanged(hasCapture: Boolean) {
        if (!hasCapture) {
            dx = 0f
            dy = 0f
            flushQueued = false
            Choreographer.getInstance().removeFrameCallback(flushOnFrame)
            send("u")
        } else {
            send("l")
        }
    }

    fun onKey(event: KeyEvent): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return false
        val w = web ?: return false
        if (!w.hasPointerCapture()) return false
        if (event.keyCode == KeyEvent.KEYCODE_ESCAPE) {
            if (event.action == KeyEvent.ACTION_DOWN && !escapeHeld) {
                escapeHeld = true
                unlock()
            } else if (event.action == KeyEvent.ACTION_UP) {
                escapeHeld = false
            }
            return true
        }
        return false
    }

    fun destroy() {
        Choreographer.getInstance().removeFrameCallback(flushOnFrame)
        closePort()
        web = null
    }

    private fun lock() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val w = web ?: return
        w.requestFocus()
        w.requestPointerCapture()
    }

    private fun unlock() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val w = web ?: return
        if (w.hasPointerCapture()) {
            w.releasePointerCapture()
        }
    }

    private fun onCaptured(event: MotionEvent): Boolean {
        val action = event.actionMasked
        if (action == MotionEvent.ACTION_MOVE || action == MotionEvent.ACTION_HOVER_MOVE) {
            val isRel = event.isFromSource(InputDevice.SOURCE_MOUSE_RELATIVE)
            for (i in 0 until event.historySize) {
                dx += if (isRel) event.getHistoricalX(i) else event.getHistoricalAxisValue(MotionEvent.AXIS_RELATIVE_X, i)
                dy += if (isRel) event.getHistoricalY(i) else event.getHistoricalAxisValue(MotionEvent.AXIS_RELATIVE_Y, i)
            }
            dx += if (isRel) event.x else event.getAxisValue(MotionEvent.AXIS_RELATIVE_X)
            dy += if (isRel) event.y else event.getAxisValue(MotionEvent.AXIS_RELATIVE_Y)
            if (!flushQueued) {
                flushQueued = true
                Choreographer.getInstance().postFrameCallback(flushOnFrame)
            }
            return true
        }
        if (action == MotionEvent.ACTION_SCROLL) {
            val v = event.getAxisValue(MotionEvent.AXIS_VSCROLL)
            if (v != 0f) {
                send(if (v > 0f) "w,-1" else "w,1")
            }
            return true
        }
        if (action == MotionEvent.ACTION_BUTTON_PRESS || action == MotionEvent.ACTION_BUTTON_RELEASE) {
            val btn = domButton(event.actionButton)
            flush()
            if (btn >= 0) {
                send("b,$btn,${if (action == MotionEvent.ACTION_BUTTON_PRESS) 1 else 0}")
            }
            return true
        }
        return true
    }

    private fun flush() {
        val ix = dx.toInt()
        val iy = dy.toInt()
        if (ix == 0 && iy == 0) return
        dx -= ix
        dy -= iy
        send("m,$ix,$iy")
    }

    private fun domButton(actionButton: Int): Int = when (actionButton) {
        MotionEvent.BUTTON_PRIMARY -> 0
        MotionEvent.BUTTON_TERTIARY -> 1
        MotionEvent.BUTTON_SECONDARY -> 2
        MotionEvent.BUTTON_BACK -> 3
        MotionEvent.BUTTON_FORWARD -> 4
        else -> -1
    }

    fun sendGyro(wx: Float, wy: Float, wz: Float, dt: Float): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return false
        val p = port ?: return false
        return try {
            p.postMessage(WebMessage(String.format(Locale.US, "g,%.3f,%.3f,%.3f,%.4f", wx, wy, wz, dt)))
            true
        } catch (_: Exception) {
            false
        }
    }

    private fun send(msg: String) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.M) return
        try {
            port?.postMessage(WebMessage(msg))
        } catch (_: Exception) {
            // ignore closed port
        }
    }

    private fun closePort() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
            try {
                port?.close()
            } catch (_: Exception) {
                // ignore
            }
        }
        port = null
    }
}
