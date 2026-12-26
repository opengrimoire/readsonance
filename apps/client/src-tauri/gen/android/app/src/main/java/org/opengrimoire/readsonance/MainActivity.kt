package org.opengrimoire.readsonance

import android.net.wifi.WifiManager
import android.os.Build
import android.os.Bundle
import android.os.Process
import android.provider.Settings
import android.system.Os
import android.view.View
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.webkit.WebSettingsCompat
import androidx.webkit.WebViewFeature

/** The only screen of the app. It holds the web view with the interface. */
class MainActivity : TauriActivity() {
  /** Without it, many phones drop the messages with which the devices find each other. */
  private lateinit var discovery: WifiManager.MulticastLock

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    // The Rust code starts inside of the next call, and it needs the name.
    Os.setenv(DEVICE_NAME, deviceName(), true)
    discovery = applicationContext.getSystemService(WifiManager::class.java)
      .createMulticastLock("readsonance:devices")
    discovery.setReferenceCounted(false)
    super.onCreate(savedInstanceState)
    // The window has the color of the page, so a veil behind the buttons would only tint it.
    window.isNavigationBarContrastEnforced = false
    keepPageClearOfBars(findViewById(android.R.id.content))
  }

  override fun onStart() {
    super.onStart()
    discovery.acquire()
  }

  override fun onResume() {
    super.onResume()
    MusicService.showAgain(applicationContext)
  }

  override fun onStop() {
    discovery.release()
    super.onStop()
  }

  override fun onDestroy() {
    super.onDestroy()
    // The Rust code starts only once in a process, so a new screen needs a new process.
    Process.killProcess(Process.myPid())
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    // The app has its own dark theme.
    if (WebViewFeature.isFeatureSupported(WebViewFeature.ALGORITHMIC_DARKENING)) {
      WebSettingsCompat.setAlgorithmicDarkeningAllowed(webView.settings, false)
    }
  }

  /** The name that the person gave to the phone, or its model. */
  private fun deviceName(): String =
    Settings.Global.getString(contentResolver, Settings.Global.DEVICE_NAME)
      ?.takeIf { it.isNotBlank() }
      ?: Build.MODEL

  /** Gives the page the space between the bars of the system, the camera and the keyboard. */
  private fun keepPageClearOfBars(content: View) {
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val covered = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or
          WindowInsetsCompat.Type.displayCutout() or
          WindowInsetsCompat.Type.ime(),
      )
      view.setPadding(covered.left, covered.top, covered.right, covered.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }

  private companion object {
    /** The Rust code reads the name of the phone here. */
    const val DEVICE_NAME = "READSONANCE_DEVICE"
  }
}
