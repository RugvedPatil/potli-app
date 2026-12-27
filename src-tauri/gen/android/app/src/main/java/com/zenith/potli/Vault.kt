package com.zenith.potli

import android.content.ContentResolver
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.annotation.RequiresApi
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.InputStream
import java.security.KeyStore
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.UUID
import javax.crypto.AEADBadTagException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

/**
 * The photo vault: keys, encryption and files. Only Android's own crypto.
 *
 * One random 256-bit vault key encrypts every photo (AES-GCM, fresh nonce
 * each, the photo id bound in as associated data so files cannot be swapped).
 * That key is stored wrapped by a key in Android Keystore that the hardware
 * will only use right after a strong fingerprint or the phone's own screen
 * lock is confirmed. No app PIN: Android limits the attempts.
 *
 * Everything lives in noBackupFilesDir: Android's cloud backup and device
 * transfer skip it, so encrypted photos never leave the phone that can open
 * them. Decrypted bytes stay in memory; nothing plain is written to disk.
 *
 * Android 11+ only: older versions cannot offer fingerprint and screen lock
 * in one prompt bound to a key.
 */
class Vault(context: Context) {
  private val dir = File(context.noBackupFilesDir, "vault")
  private val itemsDir = File(dir, "items")
  private val keyFile = File(dir, "key.json")
  private val random = SecureRandom()

  // Raw bytes, not a SecretKeySpec, so lock() can overwrite them.
  @Volatile private var vaultKey: ByteArray? = null
  @Volatile private var lastUse = 0L

  /** True while Potli itself sent the user to a picker or system dialog. */
  @Volatile var away = false

  fun isSetUp() = keyFile.exists()

  fun isUnlocked(): Boolean {
    expireIfIdle()
    return vaultKey != null
  }

  /**
   * Step one of setting up: a fresh vault key and a cipher that will wrap it
   * once the user confirms. The cipher only works after the system prompt.
   */
  @RequiresApi(30)
  fun beginSetUp(): Pair<Cipher, ByteArray> {
    if (isSetUp()) throw IllegalStateException("The vault is already set up")
    deleteKeystoreKey()
    val cipher = Cipher.getInstance(GCM)
    cipher.init(Cipher.ENCRYPT_MODE, createKeystoreKey())
    return cipher to ByteArray(32).also(random::nextBytes)
  }

  /** Step two, after the prompt succeeded with `cipher`. */
  @Synchronized
  fun finishSetUp(cipher: Cipher, key: ByteArray) {
    cipher.updateAAD(KEY_AAD)
    val wrapped = cipher.iv + cipher.doFinal(key)
    itemsDir.mkdirs()
    val json = JSONObject().put("v", KEY_FORMAT).put("wrapped", b64(wrapped))
    writeAtomic(keyFile, json.toString().toByteArray())
    open(key)
  }

  /** A cipher ready to unwrap the vault key once the user confirms. */
  fun beginUnlock(): Cipher {
    val json = JSONObject(String(keyFile.readBytes()))
    if (json.optInt("v") != KEY_FORMAT) throw IllegalStateException(UNREADABLE)
    val wrapped = b64(json.getString("wrapped"))
    val ks = KeyStore.getInstance(KEYSTORE).apply { load(null) }
    val key = ks.getKey(ALIAS, null) as? SecretKey ?: throw IllegalStateException(UNREADABLE)
    val cipher = Cipher.getInstance(GCM)
    try {
      cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, wrapped, 0, NONCE_BYTES))
    } catch (e: KeyPermanentlyInvalidatedException) {
      // Android destroys the key when the screen lock is removed.
      throw IllegalStateException(UNREADABLE)
    }
    return cipher
  }

  @Synchronized
  fun finishUnlock(cipher: Cipher) {
    val json = JSONObject(String(keyFile.readBytes()))
    val wrapped = b64(json.getString("wrapped"))
    cipher.updateAAD(KEY_AAD)
    open(cipher.doFinal(wrapped, NONCE_BYTES, wrapped.size - NONCE_BYTES))
  }

  fun lock() {
    vaultKey?.fill(0)
    vaultKey = null
  }

  /** Everything goes, key included; there is no way back in. */
  @Synchronized
  fun erase() {
    lock()
    dir.deleteRecursively()
    deleteKeystoreKey()
  }

  fun touch() {
    lastUse = System.currentTimeMillis()
  }

  data class Item(val id: String, val mime: String, val bytes: Int, val width: Int, val height: Int)

  /** Copies, encrypts and verifies one photo. The original is not touched. */
  fun importPhoto(resolver: ContentResolver, uri: Uri): Item {
    val key = requireKey()
    val mime = resolver.getType(uri)?.lowercase()
    if (mime == null || !mime.startsWith("image/")) throw IllegalArgumentException("Not a picture")
    val bytes = resolver.openInputStream(uri)?.use { readCapped(it, MAX_PHOTO_BYTES) }
      ?: throw IllegalStateException("Could not open that photo")
    val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
    if (bounds.outWidth <= 0 || bounds.outHeight <= 0) throw IllegalArgumentException("Not a picture")
    val thumb = toJpeg(bytes, THUMB_SIDE, 80) ?: throw IllegalArgumentException("Not a picture")

    val id = UUID.randomUUID().toString().replace("-", "")
    itemsDir.mkdirs()
    try {
      writeAtomic(file(id, FULL), byteArrayOf(FORMAT) + seal(key, bytes, aad(id, FULL)))
      writeAtomic(file(id, THUMB), byteArrayOf(FORMAT) + seal(key, thumb, aad(id, THUMB)))
      // Read back before anyone deletes the original: the copy must open.
      if (!MessageDigest.isEqual(sha256(read(id, FULL)), sha256(bytes))) {
        throw IllegalStateException("The encrypted copy did not verify")
      }
    } catch (e: Exception) {
      remove(listOf(id))
      throw e
    }
    return Item(id, mime, bytes.size, bounds.outWidth, bounds.outHeight)
  }

  /** `kind`: FULL or THUMB. Fails if locked, missing or tampered with. */
  fun read(id: String, kind: String): ByteArray {
    val key = requireKey()
    val target = file(id, kind)
    val raw = target.readBytes()
    if (raw.isEmpty() || raw[0] != FORMAT) throw IllegalStateException("Unknown vault file")
    val blob = raw.copyOfRange(1, raw.size)
    return try {
      unseal(key, blob, aad(id, kind))
    } catch (e: AEADBadTagException) {
      rescue(target, blob, id, kind, key)
    }
  }

  /**
   * Photos moved in right after setup on the 27 Dec 2026 test build were
   * encrypted with an all-zero key. Open them with that key once and
   * re-encrypt with the real one, so nothing the user moved in is lost.
   */
  private fun rescue(target: File, blob: ByteArray, id: String, kind: String, key: SecretKeySpec): ByteArray {
    val plain = try {
      unseal(SecretKeySpec(ByteArray(32), "AES"), blob, aad(id, kind))
    } catch (e: AEADBadTagException) {
      throw IllegalStateException("This photo could not be decrypted")
    }
    writeAtomic(target, byteArrayOf(FORMAT) + seal(key, plain, aad(id, kind)))
    return plain
  }

  /** A picture the WebView can draw: the original if it is a web format. */
  fun readViewable(id: String, mime: String): Pair<ByteArray, String> {
    val bytes = read(id, FULL)
    if (mime in WEB_MIMES) return bytes to mime
    val jpeg = toJpeg(bytes, VIEW_SIDE, 88) ?: throw IllegalStateException("Could not show that photo")
    return jpeg to "image/jpeg"
  }

  fun remove(ids: List<String>) {
    for (id in ids) {
      checkId(id)
      file(id, FULL).delete()
      file(id, THUMB).delete()
    }
  }

  private fun requireKey(): SecretKeySpec {
    expireIfIdle()
    val key = vaultKey ?: throw IllegalStateException(LOCKED)
    touch()
    return SecretKeySpec(key, "AES")
  }

  // A private copy: callers may wipe their array, and that must never wipe
  // the live key (the 27 Dec bug that encrypted photos with zeros).
  private fun open(key: ByteArray) {
    lock()
    vaultKey = key.copyOf()
    touch()
  }

  private fun expireIfIdle() {
    if (!away && vaultKey != null && System.currentTimeMillis() - lastUse > IDLE_MS) lock()
  }

  private fun file(id: String, kind: String): File {
    checkId(id)
    return File(itemsDir, "$id.$kind")
  }

  // Ids come back through the WebView; only our own hex names reach the disk.
  private fun checkId(id: String) {
    if (id.length != 32 || id.any { it !in '0'..'9' && it !in 'a'..'f' }) {
      throw IllegalArgumentException("Unknown photo")
    }
  }

  @RequiresApi(30)
  private fun createKeystoreKey(): SecretKey {
    val spec = KeyGenParameterSpec.Builder(
      ALIAS,
      KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
    )
      .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
      .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
      .setKeySize(256)
      .setUserAuthenticationRequired(true)
      // 0: every use needs a fresh confirmation, bound to that one operation.
      .setUserAuthenticationParameters(
        0,
        KeyProperties.AUTH_BIOMETRIC_STRONG or KeyProperties.AUTH_DEVICE_CREDENTIAL,
      )
      // Adding a finger needs the phone's PIN, which opens the vault anyway;
      // the default would wipe every photo the day a finger is added.
      .setInvalidatedByBiometricEnrollment(false)
      .build()
    return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
      .apply { init(spec) }
      .generateKey()
  }

  private fun deleteKeystoreKey() {
    val ks = KeyStore.getInstance(KEYSTORE).apply { load(null) }
    if (ks.containsAlias(ALIAS)) ks.deleteEntry(ALIAS)
  }

  // The provider picks the nonce; it is stored in front.
  private fun seal(key: java.security.Key, plain: ByteArray, aad: ByteArray): ByteArray {
    val cipher = Cipher.getInstance(GCM)
    cipher.init(Cipher.ENCRYPT_MODE, key)
    cipher.updateAAD(aad)
    val iv = cipher.iv
    if (iv.size != NONCE_BYTES) throw IllegalStateException("Unexpected nonce size")
    return iv + cipher.doFinal(plain)
  }

  private fun unseal(key: java.security.Key, blob: ByteArray, aad: ByteArray): ByteArray {
    if (blob.size < NONCE_BYTES + 16) throw AEADBadTagException("Too short")
    val cipher = Cipher.getInstance(GCM)
    cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, blob, 0, NONCE_BYTES))
    cipher.updateAAD(aad)
    return cipher.doFinal(blob, NONCE_BYTES, blob.size - NONCE_BYTES)
  }

  private fun writeAtomic(target: File, bytes: ByteArray) {
    target.parentFile?.mkdirs()
    val tmp = File(target.parentFile, "${target.name}.tmp")
    tmp.writeBytes(bytes)
    if (!tmp.renameTo(target)) {
      tmp.delete()
      throw IllegalStateException("Could not save to the vault")
    }
  }

  companion object {
    const val LOCKED = "The vault is locked"
    const val UNREADABLE =
      "This phone can no longer open the vault (was the screen lock removed?). Erase it to start again."
    const val FULL = "full"
    const val THUMB = "thumb"
    const val MAX_PHOTO_BYTES = 64 * 1024 * 1024L
    private const val FORMAT: Byte = 1
    private const val KEY_FORMAT = 2
    private const val KEYSTORE = "AndroidKeyStore"
    private const val ALIAS = "potli_vault"
    private const val GCM = "AES/GCM/NoPadding"
    private const val NONCE_BYTES = 12
    private const val IDLE_MS = 2 * 60_000L
    private const val THUMB_SIDE = 360
    private const val VIEW_SIDE = 2048
    private val KEY_AAD = "potli-vault:key:v1".toByteArray()
    private val WEB_MIMES = setOf("image/jpeg", "image/png", "image/gif", "image/webp")

    private fun aad(id: String, kind: String) = "potli-vault:$id:$kind".toByteArray()
    private fun b64(bytes: ByteArray) = Base64.encodeToString(bytes, Base64.NO_WRAP)
    private fun b64(text: String) = Base64.decode(text, Base64.NO_WRAP)
    private fun sha256(bytes: ByteArray) = MessageDigest.getInstance("SHA-256").digest(bytes)

    fun readCapped(input: InputStream, cap: Long): ByteArray {
      val out = ByteArrayOutputStream()
      val buf = ByteArray(64 * 1024)
      var total = 0L
      while (true) {
        val n = input.read(buf)
        if (n < 0) break
        total += n
        if (total > cap) throw IllegalStateException("That photo is too large")
        out.write(buf, 0, n)
      }
      return out.toByteArray()
    }

    /** Upright JPEG no larger than `side`, EXIF stripped; null if undecodable. */
    fun toJpeg(bytes: ByteArray, side: Int, quality: Int): ByteArray? {
      val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
      BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
      if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
      var sample = 1
      while (maxOf(bounds.outWidth, bounds.outHeight) / (sample * 2) >= side) sample *= 2
      val decoded = BitmapFactory.decodeByteArray(
        bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = sample },
      ) ?: return null
      val rotation = try {
        when (ExifInterface(ByteArrayInputStream(bytes)).getAttributeInt(
          ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL,
        )) {
          ExifInterface.ORIENTATION_ROTATE_90 -> 90f
          ExifInterface.ORIENTATION_ROTATE_180 -> 180f
          ExifInterface.ORIENTATION_ROTATE_270 -> 270f
          else -> 0f
        }
      } catch (e: Exception) {
        0f
      }
      val scale = minOf(1f, side.toFloat() / maxOf(decoded.width, decoded.height))
      val matrix = Matrix().apply {
        postScale(scale, scale)
        postRotate(rotation)
      }
      val upright = Bitmap.createBitmap(decoded, 0, 0, decoded.width, decoded.height, matrix, true)
      return ByteArrayOutputStream().use {
        upright.compress(Bitmap.CompressFormat.JPEG, quality, it)
        it.toByteArray()
      }
    }
  }
}
