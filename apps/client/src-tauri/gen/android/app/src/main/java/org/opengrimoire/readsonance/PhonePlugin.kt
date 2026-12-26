package org.opengrimoire.readsonance

import android.app.Activity
import android.content.ContentResolver
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.view.View
import androidx.activity.result.ActivityResult
import androidx.core.view.WindowCompat
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.FileNotFoundException
import java.util.concurrent.Executors

@InvokeArg
internal class PathArgs {
  lateinit var path: String
}

@InvokeArg
internal class PathsArgs {
  lateinit var paths: Array<String>
}

@InvokeArg
internal class DocumentArgs {
  lateinit var address: String
}

@InvokeArg
internal class ListenerArgs {
  lateinit var channel: Channel
}

@InvokeArg
internal class MusicArgs {
  var title: String? = null
  var artist: String? = null
  var album: String? = null
  lateinit var state: String
  lateinit var sound: String
}

@InvokeArg
internal class PageArgs {
  lateinit var color: String
  var dark: Boolean = false
}

/**
 * What the Rust code needs from Android. The interface cannot call it, because it has no permission
 * for this plugin.
 */
@TauriPlugin
class PhonePlugin(private val activity: Activity) : Plugin(activity) {
  private val resolver: ContentResolver = activity.applicationContext.contentResolver
  private val folders = MusicFolders(resolver)
  private val workers = Executors.newCachedThreadPool()

  /** Lets the person choose a folder. The path is empty when they chose nothing. */
  @Command
  fun pickFolder(invoke: Invoke) {
    val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
      .putExtra(DocumentsContract.EXTRA_INITIAL_URI, MusicFolders.START)
    try {
      startActivityForResult(invoke, intent, "folderPicked")
    } catch (error: Exception) {
      invoke.reject(error.toString())
    }
  }

  @ActivityCallback
  fun folderPicked(invoke: Invoke, result: ActivityResult) {
    val tree = result.data?.data
    if (result.resultCode != Activity.RESULT_OK || tree == null) {
      invoke.resolve(JSObject())
      return
    }
    answer(invoke) {
      val path = folders.pathOf(tree)
      if (path != null) folders.keep(tree)
      JSObject().apply {
        put("path", path)
        put("isOutside", path == null)
      }
    }
  }

  @Command
  fun keepFolders(invoke: Invoke) = answer(invoke) {
    folders.keepOnly(invoke.parseArgs(PathsArgs::class.java).paths.toList())
    JSObject()
  }

  @Command
  fun listFolder(invoke: Invoke) = answer(invoke) {
    val entries = JSArray()
    for (entry in folders.list(invoke.parseArgs(PathArgs::class.java).path)) {
      entries.put(
        JSObject().apply {
          put("name", entry.name)
          put("isFolder", entry.isFolder)
          put("bytes", entry.bytes)
          put("modified", entry.modified)
        },
      )
    }
    JSObject().apply { put("entries", entries) }
  }

  /** Opens a file of a music folder. The Rust code closes it. */
  @Command
  fun openFile(invoke: Invoke) = answer(invoke) {
    val file = folders.open(invoke.parseArgs(PathArgs::class.java).path)
    JSObject().apply { put("file", file.detachFd()) }
  }

  /** Opens a file that the person chose just now. The Rust code closes it. */
  @Command
  fun openDocument(invoke: Invoke) = answer(invoke) {
    val address = Uri.parse(invoke.parseArgs(DocumentArgs::class.java).address)
    require(address.scheme == ContentResolver.SCHEME_CONTENT) { "this is not a document" }
    val name = nameOf(address)
    val file = resolver.openFileDescriptor(address, "r")
      ?: throw FileNotFoundException("the file is away")
    JSObject().apply {
      put("name", name)
      put("file", file.detachFd())
    }
  }

  /** Sends what the person and the system do with the music. */
  @Command
  fun followMusic(invoke: Invoke) {
    val channel = invoke.parseArgs(ListenerArgs::class.java).channel
    MusicService.listener = { event ->
      channel.send(JSObject().apply { put("event", event.text) })
    }
    invoke.resolve()
  }

  @Command
  fun showMusic(invoke: Invoke) = onScreen(invoke) {
    val args = invoke.parseArgs(MusicArgs::class.java)
    val music = ShownMusic(
      title = args.title,
      artist = args.artist,
      album = args.album,
      state = ShownMusic.State.valueOf(args.state.uppercase()),
      sound = ShownMusic.Sound.valueOf(args.sound.uppercase()),
    )
    MusicService.show(activity.applicationContext, music)
  }

  @Command
  fun hideMusic(invoke: Invoke) = onScreen(invoke) {
    MusicService.hide(activity.applicationContext)
  }

  /** Gives the bars of the system the color of the page. */
  @Command
  fun paintBars(invoke: Invoke) = onScreen(invoke) {
    val page = invoke.parseArgs(PageArgs::class.java)
    val content = activity.findViewById<View>(android.R.id.content)
    content.setBackgroundColor(Color.parseColor(page.color))
    WindowCompat.getInsetsController(activity.window, content).apply {
      isAppearanceLightStatusBars = !page.dark
      isAppearanceLightNavigationBars = !page.dark
    }
  }

  /** Goes to the screen of the phone. The music continues. */
  @Command
  fun leave(invoke: Invoke) = onScreen(invoke) {
    activity.moveTaskToBack(true)
  }

  private fun nameOf(address: Uri): String? =
    resolver.query(address, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
      if (it.moveToFirst()) it.getString(0) else null
    }

  /** Work with files, which can take long. */
  private fun answer(invoke: Invoke, work: () -> JSObject) {
    workers.execute {
      try {
        invoke.resolve(work())
      } catch (error: Exception) {
        invoke.reject(error.toString())
      }
    }
  }

  /** Work with the screen or the service, which only the main thread can do. */
  private fun onScreen(invoke: Invoke, work: () -> Unit) {
    Handler(Looper.getMainLooper()).post {
      try {
        work()
        invoke.resolve()
      } catch (error: Exception) {
        invoke.reject(error.toString())
      }
    }
  }
}
