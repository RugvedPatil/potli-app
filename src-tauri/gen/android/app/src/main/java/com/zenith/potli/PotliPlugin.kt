package com.zenith.potli

import android.app.Activity
import android.app.KeyguardManager
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricPrompt
import android.media.ExifInterface
import android.net.Uri
import android.os.Build
import android.os.CancellationSignal
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.util.Base64
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import androidx.activity.result.IntentSenderRequest
import androidx.annotation.RequiresApi
import androidx.core.content.FileProvider
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.io.InputStream
import java.util.UUID
import javax.crypto.Cipher

/**
 * Potli's only native code: the Android pieces a WebView cannot reach.
 * Share in and out, clipboard, picture picking, and backup files.
 *
 * Needs no permissions: the photo picker, the camera app and the document
 * picker each grant access to just what the user chose. Files handed to
 * Rust live in this app's private cache and Rust deletes them after reading.
 * The photo vault is the exception: its decrypted bytes go over the bridge
 * in memory and never touch the disk (see Vault.kt).
 */
@TauriPlugin
class PotliPlugin(private val activity: Activity) : Plugin(activity) {
  private var sharedText: String? = null
  private val vault = Vault(activity)
  // Originals of the last import, deleted only once Rust has saved the records.
  private val pendingOriginals = mutableListOf<Uri>()
  private var pendingDelete = Triple(0, 0, 0) // media, others deleted, others kept

  override fun load(webView: WebView) {
    readShare(activity.intent)
  }

  // Leaving the app locks the vault, unless Potli itself opened a picker.
  override fun onStop() {
    if (!vault.away) vault.lock()
  }

  override fun onNewIntent(intent: Intent) {
    readShare(intent)
  }

  private fun readShare(intent: Intent?) {
    if (intent?.action != Intent.ACTION_SEND || intent.type?.startsWith("text/") != true) return
    val text = intent.getStringExtra(Intent.EXTRA_TEXT) ?: return
    // Cap it like any untrusted text; Rust validates the link itself.
    sharedText = text.take(MAX_SHARED_CHARS)
    // Consumed: a later recreate of the activity must not share it again.
    intent.action = null
  }

  /** The text shared into Potli since the last call, once. */
  @Command
  fun takeShared(invoke: Invoke) {
    val text = sharedText
    sharedText = null
    invoke.resolve(JSObject().put("text", text))
  }

  @Command
  fun readClipboard(invoke: Invoke) {
    val clip = clipboard().primaryClip
    val text = if (clip != null && clip.itemCount > 0) {
      clip.getItemAt(0).coerceToText(activity)?.toString()?.take(MAX_SHARED_CHARS)
    } else null
    invoke.resolve(JSObject().put("text", text))
  }

  @Command
  fun writeClipboard(invoke: Invoke) {
    val text = invoke.getArgs().getString("text", "") ?: ""
    clipboard().setPrimaryClip(ClipData.newPlainText("Potli", text))
    invoke.resolve()
  }

  @Command
  fun shareText(invoke: Invoke) {
    val text = invoke.getArgs().getString("text", "") ?: ""
    val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text)
    activity.startActivity(Intent.createChooser(send, null))
    invoke.resolve()
  }

  /** `source`: gallery, camera or clipboard. Resolves `{path}`, null if cancelled. */
  @Command
  fun pickImage(invoke: Invoke) {
    when (invoke.getArgs().getString("source", "")) {
      "gallery" -> {
        val intent = if (Build.VERSION.SDK_INT >= 33) {
          Intent(MediaStore.ACTION_PICK_IMAGES).setType("image/*")
        } else {
          Intent(Intent.ACTION_GET_CONTENT).setType("image/*").addCategory(Intent.CATEGORY_OPENABLE)
        }
        startActivityForResult(invoke, intent, "pickedImage")
      }
      "camera" -> {
        val shot = cameraFile()
        shot.delete()
        val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", shot)
        val intent = Intent(MediaStore.ACTION_IMAGE_CAPTURE)
          .putExtra(MediaStore.EXTRA_OUTPUT, uri)
          .addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_READ_URI_PERMISSION)
        try {
          startActivityForResult(invoke, intent, "tookPhoto")
        } catch (e: ActivityNotFoundException) {
          invoke.reject("No camera app found")
        }
      }
      "clipboard" -> {
        val clip = clipboard().primaryClip
        val uri = if (clip != null && clip.itemCount > 0) clip.getItemAt(0).uri else null
        if (uri == null) {
          invoke.reject("There is no picture on the clipboard")
          return
        }
        processImage(invoke) { activity.contentResolver.openInputStream(uri) }
      }
      else -> invoke.reject("Unknown picture source")
    }
  }

  @ActivityCallback
  fun pickedImage(invoke: Invoke, result: ActivityResult) {
    val uri = result.data?.data
    if (result.resultCode != Activity.RESULT_OK || uri == null) {
      invoke.resolve(JSObject().put("path", null as String?))
      return
    }
    processImage(invoke) { activity.contentResolver.openInputStream(uri) }
  }

  @ActivityCallback
  fun tookPhoto(invoke: Invoke, result: ActivityResult) {
    val shot = cameraFile()
    if (result.resultCode != Activity.RESULT_OK || !shot.exists()) {
      invoke.resolve(JSObject().put("path", null as String?))
      return
    }
    processImage(invoke, cleanup = { shot.delete() }) { shot.inputStream() }
  }

  /** Asks where to save, then writes `text` there. Resolves `{saved}`. */
  @Command
  fun saveDocument(invoke: Invoke) {
    val name = invoke.getArgs().getString("name", "potli-backup.json")
    val intent = Intent(Intent.ACTION_CREATE_DOCUMENT)
      .addCategory(Intent.CATEGORY_OPENABLE)
      .setType("application/json")
      .putExtra(Intent.EXTRA_TITLE, name)
    startActivityForResult(invoke, intent, "savedDocument")
  }

  @ActivityCallback
  fun savedDocument(invoke: Invoke, result: ActivityResult) {
    val uri = result.data?.data
    if (result.resultCode != Activity.RESULT_OK || uri == null) {
      invoke.resolve(JSObject().put("saved", false))
      return
    }
    val text = invoke.getArgs().getString("text", "") ?: ""
    background(invoke) {
      // "wt" truncates: overwriting a longer old backup must not leave its tail.
      activity.contentResolver.openOutputStream(uri, "wt")?.use { it.write(text.toByteArray()) }
        ?: throw IllegalStateException("Could not open that file for writing")
      invoke.resolve(JSObject().put("saved", true))
    }
  }

  /** Asks for a file and copies it to private cache. Resolves `{path}`, null if cancelled. */
  @Command
  fun openDocument(invoke: Invoke) {
    val intent = Intent(Intent.ACTION_OPEN_DOCUMENT)
      .addCategory(Intent.CATEGORY_OPENABLE)
      .setType("*/*")
      .putExtra(Intent.EXTRA_MIME_TYPES, arrayOf("application/json", "text/plain", "application/octet-stream"))
    startActivityForResult(invoke, intent, "openedDocument")
  }

  @ActivityCallback
  fun openedDocument(invoke: Invoke, result: ActivityResult) {
    val uri = result.data?.data
    if (result.resultCode != Activity.RESULT_OK || uri == null) {
      invoke.resolve(JSObject().put("path", null as String?))
      return
    }
    background(invoke) {
      val out = tempFile("json")
      activity.contentResolver.openInputStream(uri)?.use { input ->
        out.outputStream().use { output -> copyCapped(input, output, MAX_DOCUMENT_BYTES) }
      } ?: throw IllegalStateException("Could not open that file")
      invoke.resolve(JSObject().put("path", out.absolutePath))
    }
  }

  // ---- Photo vault ---------------------------------------------------------

  @Command
  fun vaultState(invoke: Invoke) {
    val keyguard = activity.getSystemService(Context.KEYGUARD_SERVICE) as KeyguardManager
    invoke.resolve(
      JSObject()
        .put("supported", Build.VERSION.SDK_INT >= 30)
        .put("deviceSecure", keyguard.isDeviceSecure)
        .put("setUp", vault.isSetUp())
        .put("unlocked", vault.isUnlocked())
    )
  }

  /** Creates the vault key after a fingerprint or screen-lock check. Resolves `{ok}`. */
  @Command
  fun vaultSetUp(invoke: Invoke) {
    if (Build.VERSION.SDK_INT < 30) {
      invoke.reject(NEEDS_ANDROID_11)
      return
    }
    val (cipher, key) = try {
      vault.beginSetUp()
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not set up the vault")
      return
    }
    confirm(invoke, cipher, "Turn on the photo vault") { vault.finishSetUp(it, key) }
  }

  /** Opens the vault after a fingerprint or screen-lock check. Resolves `{ok}`. */
  @Command
  fun vaultUnlock(invoke: Invoke) {
    if (Build.VERSION.SDK_INT < 30) {
      invoke.reject(NEEDS_ANDROID_11)
      return
    }
    val cipher = try {
      vault.beginUnlock()
    } catch (e: Exception) {
      invoke.reject(e.message ?: Vault.UNREADABLE)
      return
    }
    confirm(invoke, cipher, "Unlock the photo vault") { vault.finishUnlock(it) }
  }

  /**
   * The system prompt: strong fingerprint or face, or the phone's PIN,
   * pattern or password. The key only works with the cipher it approves.
   * Cancelling resolves `{ok: false}`; failures reject with Android's text.
   */
  @RequiresApi(30)
  private fun confirm(invoke: Invoke, cipher: Cipher, title: String, done: (Cipher) -> Unit) {
    activity.runOnUiThread {
      vault.away = true
      val prompt = BiometricPrompt.Builder(activity)
        .setTitle(title)
        .setSubtitle("Use your fingerprint or screen lock")
        .setAllowedAuthenticators(
          BiometricManager.Authenticators.BIOMETRIC_STRONG or
            BiometricManager.Authenticators.DEVICE_CREDENTIAL
        )
        .build()
      prompt.authenticate(
        BiometricPrompt.CryptoObject(cipher),
        CancellationSignal(),
        activity.mainExecutor,
        object : BiometricPrompt.AuthenticationCallback() {
          override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
            vault.away = false
            val approved = result.cryptoObject?.cipher
            if (approved == null) {
              invoke.reject("The phone did not approve the vault key")
              return
            }
            background(invoke) {
              done(approved)
              invoke.resolve(JSObject().put("ok", true))
            }
          }

          override fun onAuthenticationError(code: Int, message: CharSequence) {
            vault.away = false
            when (code) {
              // No negative button: the screen-lock option takes its place.
              BiometricPrompt.BIOMETRIC_ERROR_USER_CANCELED,
              BiometricPrompt.BIOMETRIC_ERROR_CANCELED ->
                invoke.resolve(JSObject().put("ok", false))
              else -> invoke.reject(message.toString())
            }
          }
          // A single unrecognised finger: the prompt stays up and says so.
        },
      )
    }
  }

  @Command
  fun vaultLock(invoke: Invoke) {
    vault.lock()
    invoke.resolve()
  }

  @Command
  fun vaultErase(invoke: Invoke) {
    background(invoke) {
      vault.erase()
      pendingOriginals.clear()
      invoke.resolve()
    }
  }

  /** Blocks screenshots and blanks the app in Recents while the vault is open. */
  @Command
  fun vaultSecure(invoke: Invoke) {
    val on = invoke.getArgs().getBoolean("on", false)
    activity.runOnUiThread {
      if (on) {
        activity.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
      } else {
        activity.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
      }
      invoke.resolve()
    }
  }

  /** Picks photos and encrypts copies. Resolves `{items, failed}`; originals stay. */
  @Command
  fun vaultImport(invoke: Invoke) {
    if (!vault.isUnlocked()) {
      invoke.reject(Vault.LOCKED)
      return
    }
    // The document picker, not the photo picker: its answers map to MediaStore
    // entries that Android lets us ask to delete.
    val intent = Intent(Intent.ACTION_OPEN_DOCUMENT)
      .addCategory(Intent.CATEGORY_OPENABLE)
      .setType("image/*")
      .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
    vault.away = true
    startActivityForResult(invoke, intent, "vaultPicked")
  }

  @ActivityCallback
  fun vaultPicked(invoke: Invoke, result: ActivityResult) {
    vault.away = false
    vault.touch()
    val data = result.data
    val uris = mutableListOf<Uri>()
    if (result.resultCode == Activity.RESULT_OK && data != null) {
      val clip = data.clipData
      if (clip != null) {
        for (i in 0 until clip.itemCount) clip.getItemAt(i).uri?.let(uris::add)
      } else {
        data.data?.let(uris::add)
      }
    }
    background(invoke) {
      synchronized(pendingOriginals) { pendingOriginals.clear() }
      val items = JSArray()
      var failed = 0
      for (uri in uris.take(MAX_VAULT_IMPORT)) {
        try {
          val item = vault.importPhoto(activity.contentResolver, uri)
          items.put(
            JSObject()
              .put("id", item.id)
              .put("mime", item.mime)
              .put("bytes", item.bytes)
              .put("width", item.width)
              .put("height", item.height)
          )
          synchronized(pendingOriginals) { pendingOriginals.add(uri) }
        } catch (e: Exception) {
          if (e.message == Vault.LOCKED) throw e
          failed += 1
        }
      }
      failed += maxOf(0, uris.size - MAX_VAULT_IMPORT)
      invoke.resolve(JSObject().put("items", items).put("failed", failed))
    }
  }

  /**
   * Deletes the originals of the last import. Gallery photos go through
   * Android's own "allow Potli to delete" dialog. Resolves `{deleted, kept}`.
   */
  @Command
  fun vaultDeleteOriginals(invoke: Invoke) {
    val uris = synchronized(pendingOriginals) { pendingOriginals.toList().also { pendingOriginals.clear() } }
    val media = mutableListOf<Uri>()
    var othersDeleted = 0
    var othersKept = 0
    for (uri in uris) {
      val asMedia = if (Build.VERSION.SDK_INT >= 30) mediaUri(uri) else null
      when {
        asMedia != null -> media.add(asMedia)
        deleteDocument(uri) -> othersDeleted += 1
        else -> othersKept += 1
      }
    }
    if (media.isEmpty() || Build.VERSION.SDK_INT < 30) {
      invoke.resolve(JSObject().put("deleted", othersDeleted).put("kept", othersKept + media.size))
      return
    }
    try {
      val request = MediaStore.createDeleteRequest(activity.contentResolver, media)
      pendingDelete = Triple(media.size, othersDeleted, othersKept)
      vault.away = true
      startIntentSenderForResult(
        invoke,
        IntentSenderRequest.Builder(request.intentSender).build(),
        "vaultOriginalsDeleted",
      )
    } catch (e: Exception) {
      invoke.resolve(JSObject().put("deleted", othersDeleted).put("kept", othersKept + media.size))
    }
  }

  @ActivityCallback
  fun vaultOriginalsDeleted(invoke: Invoke, result: ActivityResult) {
    vault.away = false
    vault.touch()
    val (media, othersDeleted, othersKept) = pendingDelete
    val ok = result.resultCode == Activity.RESULT_OK
    invoke.resolve(
      JSObject()
        .put("deleted", othersDeleted + if (ok) media else 0)
        .put("kept", othersKept + if (ok) 0 else media)
    )
  }

  /** `kind`: thumb or view. Resolves `{data}` as base64, decrypted in memory only. */
  @Command
  fun vaultRead(invoke: Invoke) {
    val args = invoke.getArgs()
    val id = args.getString("id", "") ?: ""
    val kind = args.getString("kind", "") ?: ""
    val mime = args.getString("mime", "") ?: ""
    background(invoke) {
      val bytes = when (kind) {
        "thumb" -> vault.read(id, Vault.THUMB)
        "view" -> vault.readViewable(id, mime).first
        else -> throw IllegalArgumentException("Unknown kind")
      }
      invoke.resolve(JSObject().put("data", Base64.encodeToString(bytes, Base64.NO_WRAP)))
    }
  }

  /** Writes a decrypted copy to Pictures/Potli. The vault keeps its copy. */
  @Command
  fun vaultExport(invoke: Invoke) {
    val args = invoke.getArgs()
    val id = args.getString("id", "") ?: ""
    val mime = args.getString("mime", "image/jpeg") ?: "image/jpeg"
    if (Build.VERSION.SDK_INT < 29) {
      invoke.reject("Saving to the gallery needs Android 10 or newer")
      return
    }
    background(invoke) {
      val bytes = vault.read(id, Vault.FULL)
      val ext = mime.substringAfter("image/").substringBefore('+').take(8).ifEmpty { "jpg" }
      val values = ContentValues().apply {
        put(MediaStore.Images.Media.DISPLAY_NAME, "potli-${System.currentTimeMillis()}.$ext")
        put(MediaStore.Images.Media.MIME_TYPE, mime)
        put(MediaStore.Images.Media.RELATIVE_PATH, "Pictures/Potli")
        put(MediaStore.Images.Media.IS_PENDING, 1)
      }
      val resolver = activity.contentResolver
      val uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
        ?: throw IllegalStateException("Could not save to the gallery")
      try {
        resolver.openOutputStream(uri, "w")?.use { it.write(bytes) }
          ?: throw IllegalStateException("Could not save to the gallery")
        resolver.update(uri, ContentValues().apply { put(MediaStore.Images.Media.IS_PENDING, 0) }, null, null)
      } catch (e: Exception) {
        resolver.delete(uri, null, null)
        throw e
      }
      invoke.resolve()
    }
  }

  @Command
  fun vaultRemove(invoke: Invoke) {
    val ids = invoke.getArgs().getJSONArray("ids")
    background(invoke) {
      vault.remove((0 until ids.length()).map { ids.getString(it) })
      invoke.resolve()
    }
  }

  // Picker answers are document URIs; MediaStore can name the same photo.
  private fun mediaUri(uri: Uri): Uri? {
    if (uri.authority == MediaStore.AUTHORITY) {
      return if (uri.pathSegments.firstOrNull() == "picker") null else uri
    }
    return try {
      if (Build.VERSION.SDK_INT >= 29) MediaStore.getMediaUri(activity, uri) else null
    } catch (e: Exception) {
      null
    }
  }

  private fun deleteDocument(uri: Uri): Boolean = try {
    DocumentsContract.isDocumentUri(activity, uri) &&
      DocumentsContract.deleteDocument(activity.contentResolver, uri)
  } catch (e: Exception) {
    false
  }

  // Decoding and re-encoding a camera photo takes a moment: keep it off the UI thread.
  private fun processImage(invoke: Invoke, cleanup: () -> Unit = {}, open: () -> InputStream?) {
    background(invoke) {
      try {
        val path = toJpeg(open) ?: throw IllegalStateException("That is not a picture Potli can read")
        invoke.resolve(JSObject().put("path", path))
      } finally {
        cleanup()
      }
    }
  }

  private fun background(invoke: Invoke, work: () -> Unit) {
    Thread {
      try {
        work()
      } catch (e: Exception) {
        invoke.reject(e.message ?: "Something went wrong")
      }
    }.start()
  }

  /**
   * Any picture to an upright JPEG no larger than MAX_SIDE, under the 1 MB
   * limit Rust enforces. Also strips EXIF, so no location leaves the photo.
   */
  private fun toJpeg(open: () -> InputStream?): String? {
    // A bounds-only decode always returns null; the size lands in `bounds`.
    // So a missing stream, not a null result, is the failure to check here.
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    val first = open() ?: return null
    first.use { BitmapFactory.decodeStream(it, null, bounds) }
    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null

    var sample = 1
    while (maxOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= MAX_SIDE) sample *= 2
    val decoded = open()?.use {
      BitmapFactory.decodeStream(it, null, BitmapFactory.Options().apply { inSampleSize = sample })
    } ?: return null

    val rotation = try {
      open()?.use { ExifInterface(it).rotationDegrees } ?: 0
    } catch (e: Exception) {
      0
    }
    val scale = minOf(1f, MAX_SIDE.toFloat() / maxOf(decoded.width, decoded.height))
    val matrix = Matrix().apply {
      postScale(scale, scale)
      postRotate(rotation.toFloat())
    }
    val upright = Bitmap.createBitmap(decoded, 0, 0, decoded.width, decoded.height, matrix, true)

    val out = tempFile("jpg")
    for (quality in intArrayOf(85, 70, 50)) {
      out.outputStream().use { upright.compress(Bitmap.CompressFormat.JPEG, quality, it) }
      if (out.length() <= MAX_IMAGE_BYTES) return out.absolutePath
    }
    out.delete()
    return null
  }

  private fun copyCapped(input: InputStream, output: java.io.OutputStream, cap: Long) {
    val buf = ByteArray(64 * 1024)
    var total = 0L
    while (true) {
      val n = input.read(buf)
      if (n < 0) break
      total += n
      if (total > cap) throw IllegalStateException("That file is too large")
      output.write(buf, 0, n)
    }
  }

  private fun clipboard() = activity.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager

  private fun cameraFile() = File(File(activity.cacheDir, "camera").apply { mkdirs() }, "shot.jpg")

  private fun tempFile(ext: String) =
    File(File(activity.cacheDir, "handoff").apply { mkdirs() }, "${UUID.randomUUID()}.$ext")

  companion object {
    private const val MAX_SHARED_CHARS = 10_000
    private const val MAX_SIDE = 1024
    private const val MAX_IMAGE_BYTES = 1024 * 1024L
    private const val MAX_DOCUMENT_BYTES = 32 * 1024 * 1024L
    private const val MAX_VAULT_IMPORT = 50
    private const val NEEDS_ANDROID_11 = "The photo vault needs Android 11 or newer"
  }
}

private val ExifInterface.rotationDegrees: Int
  get() = when (getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)) {
    ExifInterface.ORIENTATION_ROTATE_90 -> 90
    ExifInterface.ORIENTATION_ROTATE_180 -> 180
    ExifInterface.ORIENTATION_ROTATE_270 -> 270
    else -> 0
  }
