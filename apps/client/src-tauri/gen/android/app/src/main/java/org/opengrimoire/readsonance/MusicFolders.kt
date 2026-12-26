package org.opengrimoire.readsonance

import android.content.ContentResolver
import android.content.Intent
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import java.io.FileNotFoundException

/**
 * The folders that the person gave to the app.
 *
 * Android names a folder as `primary:Music/Albums`. The Rust code has paths, so it gets
 * `/primary/Music/Albums`. Only the storage of the phone and its cards have names of this kind.
 */
internal class MusicFolders(private val resolver: ContentResolver) {
  /** Something inside a folder. */
  class Entry(val name: String, val isFolder: Boolean, val bytes: Long, val modified: Long)

  /** The path of a folder that the person chose, or nothing when it is not on the storage. */
  fun pathOf(tree: Uri): String? {
    if (tree.authority != STORAGE) return null
    val id = DocumentsContract.getTreeDocumentId(tree)
    val volume = id.substringBefore(':', "")
    if (volume.isEmpty() || '/' in volume) return null
    val folder = id.substringAfter(':').trim('/')
    return if (folder.isEmpty()) "/$volume" else "/$volume/$folder"
  }

  /** Keeps the access to a folder after a restart. */
  fun keep(tree: Uri) {
    resolver.takePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION)
  }

  /** Gives back the access to the folders that hold none of these paths. */
  fun keepOnly(paths: List<String>) {
    val needed = paths.map(::idOf)
    for (tree in given()) {
      if (needed.none { holds(tree, it) }) {
        resolver.releasePersistableUriPermission(tree, Intent.FLAG_GRANT_READ_URI_PERMISSION)
      }
    }
  }

  /** What is in a folder. */
  fun list(path: String): List<Entry> {
    val id = idOf(path)
    val children = DocumentsContract.buildChildDocumentsUriUsingTree(treeWith(id), id)
    val cursor = resolver.query(children, COLUMNS, null, null, null)
      ?: throw FileNotFoundException("the folder is away")
    return cursor.use {
      val entries = ArrayList<Entry>(it.count)
      while (it.moveToNext()) {
        // The name that the system shows can be another one.
        val name = it.getString(0).substringAfter(':').substringAfterLast('/')
        entries += Entry(
          name = name,
          isFolder = it.getString(1) == Document.MIME_TYPE_DIR,
          bytes = it.getLong(2),
          modified = it.getLong(3),
        )
      }
      entries
    }
  }

  /** Opens a file to read it. */
  fun open(path: String): ParcelFileDescriptor {
    val id = idOf(path)
    val file = DocumentsContract.buildDocumentUriUsingTree(treeWith(id), id)
    return resolver.openFileDescriptor(file, "r") ?: throw FileNotFoundException("the file is away")
  }

  private fun treeWith(id: String): Uri = given().firstOrNull { holds(it, id) }
    ?: throw SecurityException("the app has no access to the folder")

  private fun given(): List<Uri> = resolver.persistedUriPermissions
    .filter { it.isReadPermission && it.uri.authority == STORAGE }
    .map { it.uri }

  private fun holds(tree: Uri, id: String): Boolean {
    val root = DocumentsContract.getTreeDocumentId(tree)
    return id == root || id.startsWith(if (root.endsWith(':')) root else "$root/")
  }

  private fun idOf(path: String): String {
    val whole = path.removePrefix("/")
    return "${whole.substringBefore('/')}:${whole.substringAfter('/', "")}"
  }

  companion object {
    private const val STORAGE = "com.android.externalstorage.documents"
    private val COLUMNS = arrayOf(
      Document.COLUMN_DOCUMENT_ID,
      Document.COLUMN_MIME_TYPE,
      Document.COLUMN_SIZE,
      Document.COLUMN_LAST_MODIFIED,
    )

    /** Where the window of the system starts, because music is usually there. */
    val START: Uri = DocumentsContract.buildDocumentUri(STORAGE, "primary:Music")
  }
}
