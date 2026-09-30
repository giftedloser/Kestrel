package com.kestrel.player

import android.graphics.Bitmap
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import android.view.WindowManager
import android.webkit.WebView
import androidx.annotation.Keep
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import java.io.File

// Kestrel Player on Android TV, Fire TV, and Android boxes: a signage screen never sleeps,
// shows no system bars, and plays muted videos without a tap.
class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    WindowCompat.setDecorFitsSystemWindows(window, false)
    WindowInsetsControllerCompat(window, window.decorView).let {
      it.hide(WindowInsetsCompat.Type.systemBars())
      it.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    webView.settings.mediaPlaybackRequiresUserGesture = false
  }

  // Screenshots for the admin app. The player calls this (see capture() in lib.rs); it copies what's
  // on screen, video included, and writes a 640px-wide JPEG to path once it's ready. Android 8 or newer.
  @Keep
  fun kestrelCapture(path: String) {
    val view = window.decorView
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O || view.width == 0 || view.height == 0) return
    val full = Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888)
    PixelCopy.request(window, full, { result ->
      if (result == PixelCopy.SUCCESS) {
        val small = Bitmap.createScaledBitmap(full, 640, 640 * full.height / full.width, true)
        val tmp = File("$path.tmp")
        tmp.outputStream().use { small.compress(Bitmap.CompressFormat.JPEG, 70, it) }
        tmp.renameTo(File(path)) // whole file or nothing, since the player is waiting for it
        small.recycle()
      }
      full.recycle()
    }, Handler(Looper.getMainLooper()))
  }
}
