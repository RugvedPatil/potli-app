package com.zenith.potli

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricPrompt
import android.media.ExifInterface
import android.os.Build
import android.os.CancellationSignal
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.util.Base64
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import androidx.annotation.RequiresApi
import androidx.core.content.FileProvider
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.json.JSONObject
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
 * Locked potlis are the exception: their keys and crypto live here (see
 * Locks.kt), and decrypted pieces cross the bridge in memory only.
 */
@TauriPlugin
class PotliPlugin(private val activity: Activity) : Plugin(activity) {
  private var sharedText: String? = null
  private val locks = Locks()

  override fun load(webView: WebView) {
    readShare(activity.intent)
  }

  // Leaving the app closes every open potli, unless Potli itself showed a prompt.
  override fun onStop() {
    if (!locks.away) {
      locks.close(null)
      secureWindow()
    }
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

  /** Shares one picture from cache/share/ (Rust wrote it), with optional text. */
  @Command
  fun shareImage(invoke: Invoke) {
    val args = invoke.getArgs()
    val file = File(args.getString("path", "") ?: "").canonicalFile
    val mime = args.getString("mime", "image/jpeg") ?: "image/jpeg"
    val text = args.getString("text", null)
    val uri = shareUri(file, mime)
    if (uri == null) {
      invoke.reject("Could not share that photo")
      return
    }
    val send = Intent(Intent.ACTION_SEND)
      .setType(mime)
      .putExtra(Intent.EXTRA_STREAM, uri)
      .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    // ClipData carries the read grant through the chooser to the chosen app.
    send.clipData = ClipData.newRawUri(null, uri)
    if (!text.isNullOrBlank()) send.putExtra(Intent.EXTRA_TEXT, text)
    activity.startActivity(Intent.createChooser(send, null))
    invoke.resolve()
  }

  /**
   * Puts a picture on the clipboard as a content URI. The clipboard grants
   * read access to whichever app pastes it, so no permission is needed.
   */
  @Command
  fun copyImage(invoke: Invoke) {
    val args = invoke.getArgs()
    val file = File(args.getString("path", "") ?: "").canonicalFile
    val mime = args.getString("mime", "image/jpeg") ?: "image/jpeg"
    val uri = shareUri(file, mime)
    if (uri == null) {
      invoke.reject("Could not copy that photo")
      return
    }
    val clipboard = activity.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
    clipboard.setPrimaryClip(ClipData.newUri(activity.contentResolver, "Photo", uri))
    invoke.resolve()
  }

  /** Only the share folder: nothing else in the app may leave through here. */
  private fun shareUri(file: File, mime: String): android.net.Uri? {
    val allowed = File(activity.cacheDir, "share").canonicalFile
    if (file.parentFile != allowed || !file.isFile || !mime.startsWith("image/")) return null
    return FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", file)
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

  // ---- Locked potlis --------------------------------------------------------

  @Command
  fun lockIsOpen(invoke: Invoke) {
    val id = invoke.getArgs().getLong("potliId")
    invoke.resolve(JSObject().put("open", locks.isOpen(id)).put("fingerprint", fingerprintReady()))
  }

  @Command
  fun lockTouch(invoke: Invoke) {
    locks.touch()
    invoke.resolve()
  }

  /** Wipes one open potli's key, or all of them when `potliId` is null. */
  @Command
  fun lockClose(invoke: Invoke) {
    val args = invoke.getArgs()
    locks.close(if (args.isNull("potliId")) null else args.getLong("potliId"))
    secureWindow()
    invoke.resolve()
  }

  @Command
  fun lockForget(invoke: Invoke) {
    val id = invoke.getArgs().getLong("potliId")
    background(invoke) {
      locks.forget(id)
      secureWindow()
      invoke.resolve()
    }
  }

  /**
   * A new key for a potli: wrapped by the passphrase, then (if the phone has
   * a strong fingerprint) by a fingerprint key after the prompt. Resolves
   * `{ok, lockId, salt, passWrapped, bioWrapped}`; ok false if cancelled.
   * The key stays open, so the potli can be sealed right away.
   */
  @Command
  fun lockCreate(invoke: Invoke) {
    if (Build.VERSION.SDK_INT < 30) {
      invoke.reject(NEEDS_ANDROID_11)
      return
    }
    val args = invoke.getArgs()
    val id = args.getLong("potliId")
    val passphrase = (args.getString("passphrase") ?: "").toCharArray()
    val rounds = args.getInt("rounds")
    background(invoke) {
      val created = try {
        locks.create(passphrase, rounds)
      } finally {
        passphrase.fill('\u0000')
      }
      val reply = JSObject()
        .put("ok", true)
        .put("lockId", b64(created.lockId))
        .put("salt", b64(created.salt))
        .put("passWrapped", b64(created.passWrapped))
      val withoutFingerprint = {
        locks.put(id, created.key)
        secureWindow()
        invoke.resolve(reply.put("bioWrapped", JSONObject.NULL))
      }
      if (!fingerprintReady()) {
        withoutFingerprint()
        return@background
      }
      val cipher = locks.bioEncryptCipher(id)
      prompt("Lock with your fingerprint", "Skip fingerprint", cipher) { result ->
        when (result) {
          is Prompt.Approved -> background(invoke) {
            val bio = locks.finishBio(result.cipher, created.key, created.lockId)
            locks.put(id, created.key)
            secureWindow()
            invoke.resolve(reply.put("bioWrapped", b64(bio)))
          }
          Prompt.Negative -> background(invoke) {
            locks.forget(id)
            withoutFingerprint()
          }
          Prompt.Cancelled -> background(invoke) {
            created.key.fill(0)
            locks.forget(id)
            invoke.resolve(JSObject().put("ok", false))
          }
          is Prompt.Failed -> background(invoke) {
            created.key.fill(0)
            locks.forget(id)
            invoke.reject(result.message)
          }
        }
      }
    }
  }

  /** Fingerprint unlock. Resolves `{result}`: open, passphrase, invalidated or cancelled. */
  @Command
  fun lockUnlock(invoke: Invoke) {
    if (Build.VERSION.SDK_INT < 30) {
      invoke.reject(NEEDS_ANDROID_11)
      return
    }
    val args = invoke.getArgs()
    val id = args.getLong("potliId")
    val lockId = b64(args.getString("lockId") ?: "")
    val wrapped = b64(args.getString("bioWrapped") ?: "")
    val answer = { r: String -> invoke.resolve(JSObject().put("result", r)) }
    if (!fingerprintReady()) {
      answer("passphrase")
      return
    }
    val cipher = try {
      locks.bioDecryptCipher(id, wrapped)
    } catch (e: KeyPermanentlyInvalidatedException) {
      null
    }
    if (cipher == null) {
      answer("invalidated")
      return
    }
    prompt("Unlock with your fingerprint", "Use passphrase", cipher) { result ->
      when (result) {
        is Prompt.Approved -> background(invoke) {
          locks.openWithBio(id, result.cipher, wrapped, lockId)
          secureWindow()
          answer("open")
        }
        Prompt.Negative -> answer("passphrase")
        Prompt.Cancelled -> answer("cancelled")
        is Prompt.Failed -> invoke.reject(result.message)
      }
    }
  }

  @Command
  fun lockUnlockPass(invoke: Invoke) {
    val args = invoke.getArgs()
    val id = args.getLong("potliId")
    val passphrase = (args.getString("passphrase") ?: "").toCharArray()
    val salt = b64(args.getString("salt") ?: "")
    val rounds = args.getInt("rounds")
    val wrapped = b64(args.getString("passWrapped") ?: "")
    val lockId = b64(args.getString("lockId") ?: "")
    background(invoke) {
      try {
        locks.openWithPass(id, passphrase, salt, rounds, wrapped, lockId)
      } finally {
        passphrase.fill('\u0000')
      }
      secureWindow()
      invoke.resolve()
    }
  }

  /** A new fingerprint key for an open potli. Resolves `{ok, bioWrapped}`. */
  @Command
  fun lockRewrap(invoke: Invoke) {
    if (Build.VERSION.SDK_INT < 30 || !fingerprintReady()) {
      invoke.resolve(JSObject().put("ok", false))
      return
    }
    val args = invoke.getArgs()
    val id = args.getLong("potliId")
    val lockId = b64(args.getString("lockId") ?: "")
    background(invoke) {
      val cipher = locks.bioEncryptCipher(id)
      prompt("Use your fingerprint again", "Not now", cipher) { result ->
        when (result) {
          is Prompt.Approved -> background(invoke) {
            val key = locks.copyKey(id)
            try {
              val bio = locks.finishBio(result.cipher, key, lockId)
              invoke.resolve(JSObject().put("ok", true).put("bioWrapped", b64(bio)))
            } finally {
              key.fill(0)
            }
          }
          is Prompt.Failed, Prompt.Negative, Prompt.Cancelled -> background(invoke) {
            // The new Keystore key was never used: remove it, keep the potli open.
            locks.deleteKeystoreKey(id)
            invoke.resolve(JSObject().put("ok", false))
          }
        }
      }
    }
  }

  @Command
  fun lockSeal(invoke: Invoke) = pieces(invoke) { id, lockId, tag, data -> locks.seal(id, lockId, tag, data) }

  @Command
  fun lockOpen(invoke: Invoke) = pieces(invoke) { id, lockId, tag, data -> locks.open(id, lockId, tag, data) }

  // Each piece in, each piece out, same order. Base64 both ways.
  private fun pieces(invoke: Invoke, work: (Long, ByteArray, String, ByteArray) -> ByteArray) {
    val args = invoke.getArgs()
    val id = args.getLong("potliId")
    val lockId = b64(args.getString("lockId") ?: "")
    val parts = args.getJSONArray("parts")
    background(invoke) {
      val out = JSArray()
      for (i in 0 until parts.length()) {
        val part = parts.getJSONObject(i)
        out.put(b64(work(id, lockId, part.getString("tag"), b64(part.getString("data")))))
      }
      invoke.resolve(JSObject().put("parts", out))
    }
  }

  private fun fingerprintReady(): Boolean =
    Build.VERSION.SDK_INT >= 30 &&
      activity.getSystemService(BiometricManager::class.java)
        .canAuthenticate(BiometricManager.Authenticators.BIOMETRIC_STRONG) == BiometricManager.BIOMETRIC_SUCCESS

  /** Screenshots blocked, and the app blanked in Recents, while any potli is open. */
  private fun secureWindow() {
    val open = locks.anyOpen()
    activity.runOnUiThread {
      if (open) {
        activity.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        idle.removeCallbacks(idleCheck)
        idle.postDelayed(idleCheck, IDLE_CHECK_MS)
      } else {
        activity.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
        idle.removeCallbacks(idleCheck)
      }
    }
  }

  // Wipes keys a minute after the last touch, even if the UI never asks.
  private val idle = Handler(Looper.getMainLooper())
  private val idleCheck: Runnable = Runnable {
    locks.expireIfIdle()
    secureWindow()
  }

  private sealed class Prompt {
    class Approved(val cipher: Cipher) : Prompt()
    object Negative : Prompt()
    object Cancelled : Prompt()
    class Failed(val message: String) : Prompt()
  }

  /**
   * The system fingerprint prompt, bound to one cipher operation: the key
   * only works with the cipher it approves. The negative button is the way
   * out to the passphrase (or to skipping, when making a lock).
   */
  @RequiresApi(30)
  private fun prompt(title: String, negative: String, cipher: Cipher, done: (Prompt) -> Unit) {
    activity.runOnUiThread {
      locks.away = true
      val finish = { r: Prompt ->
        locks.away = false
        locks.touch()
        done(r)
      }
      val prompt = BiometricPrompt.Builder(activity)
        .setTitle(title)
        .setAllowedAuthenticators(BiometricManager.Authenticators.BIOMETRIC_STRONG)
        .setNegativeButton(negative, activity.mainExecutor) { _, _ -> finish(Prompt.Negative) }
        .build()
      prompt.authenticate(
        BiometricPrompt.CryptoObject(cipher),
        CancellationSignal(),
        activity.mainExecutor,
        object : BiometricPrompt.AuthenticationCallback() {
          override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
            val approved = result.cryptoObject?.cipher
            finish(if (approved == null) Prompt.Failed("The phone did not approve the key") else Prompt.Approved(approved))
          }

          override fun onAuthenticationError(code: Int, message: CharSequence) {
            finish(
              when (code) {
                BiometricPrompt.BIOMETRIC_ERROR_USER_CANCELED,
                BiometricPrompt.BIOMETRIC_ERROR_CANCELED -> Prompt.Cancelled
                else -> Prompt.Failed(message.toString())
              }
            )
          }
          // A single unrecognised finger: the prompt stays up and says so.
        },
      )
    }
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
    private const val NEEDS_ANDROID_11 = "Locking a potli needs Android 11 or newer"
    private const val IDLE_CHECK_MS = 5_000L

    private fun b64(bytes: ByteArray) = Base64.encodeToString(bytes, Base64.NO_WRAP)
    private fun b64(text: String): ByteArray = Base64.decode(text, Base64.NO_WRAP)
  }
}

private val ExifInterface.rotationDegrees: Int
  get() = when (getAttributeInt(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL)) {
    ExifInterface.ORIENTATION_ROTATE_90 -> 90
    ExifInterface.ORIENTATION_ROTATE_180 -> 180
    ExifInterface.ORIENTATION_ROTATE_270 -> 270
    else -> 0
  }
