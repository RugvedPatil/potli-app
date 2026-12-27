package com.zenith.potli

import android.content.ContentResolver
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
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
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.PBEKeySpec
import javax.crypto.spec.SecretKeySpec

/**
 * The photo vault: keys, encryption and files. Only Android's own crypto.
 *
 * One random 256-bit vault key encrypts every photo (AES-GCM, fresh nonce
 * each, the photo id bound in as associated data so files cannot be swapped).
 * That key is stored wrapped twice over: first by a key derived from the PIN
 * (PBKDF2), then by a key that lives in Android Keystore and never leaves it.
 * Opening needs both the PIN and this phone, so a copied file is useless and
 * a short PIN cannot be brute-forced off the device.
 *
 * Everything lives in noBackupFilesDir: Android's cloud backup and device
 * transfer skip it, so encrypted photos never leave the phone that can open
 * them. Decrypted bytes stay in memory; nothing plain is written to disk.
 */
class Vault(context: Context) {
  private val dir = File(context.noBackupFilesDir, "vault")
  private val itemsDir = File(dir, "items")
  private val keyFile = File(dir, "key.json")
  private val attemptsFile = File(dir, "attempts.json")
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

  @Synchronized
  fun setUp(pin: String) {
    checkPin(pin)
    if (isSetUp()) throw IllegalStateException("The vault already has a PIN")
    itemsDir.mkdirs()
    val key = ByteArray(32).also(random::nextBytes)
    val salt = ByteArray(16).also(random::nextBytes)
    val (kdf, iterations) = kdfForDevice()
    val inner = seal(SecretKeySpec(derive(pin, salt, kdf, iterations), "AES"), key, KEY_AAD)
    val outer = seal(keystoreKey(create = true), inner, KEY_AAD)
    val json = JSONObject()
      .put("v", 1)
      .put("kdf", kdf)
      .put("iterations", iterations)
      .put("salt", b64(salt))
      .put("wrapped", b64(outer))
    writeAtomic(keyFile, json.toString().toByteArray())
    attemptsFile.delete()
    open(key)
  }

  data class UnlockResult(val ok: Boolean, val waitSeconds: Long, val triesLeft: Int)

  @Synchronized
  fun unlock(pin: String): UnlockResult {
    val wait = waitSeconds()
    if (wait > 0) return UnlockResult(false, wait, 0)
    val json = JSONObject(String(keyFile.readBytes()))
    val inner = try {
      unseal(keystoreKey(create = false), b64(json.getString("wrapped")), KEY_AAD)
    } catch (e: Exception) {
      throw IllegalStateException("This phone can no longer open the vault key")
    }
    val pinKey = derive(
      pin,
      b64(json.getString("salt")),
      json.getString("kdf"),
      json.getInt("iterations"),
    )
    return try {
      open(unseal(SecretKeySpec(pinKey, "AES"), inner, KEY_AAD))
      attemptsFile.delete()
      UnlockResult(true, 0, FREE_TRIES)
    } catch (e: AEADBadTagException) {
      UnlockResult(false, recordFailure(), maxOf(0, FREE_TRIES - failures()))
    }
  }

  fun lock() {
    vaultKey?.fill(0)
    vaultKey = null
  }

  /** Seconds before another PIN may be tried; 0 if now. */
  fun waitSeconds(): Long {
    val until = readAttempts().optLong("until", 0)
    return maxOf(0, (until - System.currentTimeMillis() + 999) / 1000)
  }

  /** Forgotten PIN: everything goes, there is no way back in. */
  @Synchronized
  fun erase() {
    lock()
    dir.deleteRecursively()
    val ks = KeyStore.getInstance(KEYSTORE).apply { load(null) }
    if (ks.containsAlias(ALIAS)) ks.deleteEntry(ALIAS)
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
    val raw = file(id, kind).readBytes()
    if (raw.isEmpty() || raw[0] != FORMAT) throw IllegalStateException("Unknown vault file")
    return unseal(key, raw.copyOfRange(1, raw.size), aad(id, kind))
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

  private fun open(key: ByteArray) {
    lock()
    vaultKey = key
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

  private fun failures() = readAttempts().optInt("fails", 0)

  /** Counts a wrong PIN; from the sixth on, each costs a doubling wait. */
  private fun recordFailure(): Long {
    val fails = failures() + 1
    val waitMs = if (fails > FREE_TRIES) {
      minOf(MAX_WAIT_MS, BASE_WAIT_MS shl minOf(20, fails - FREE_TRIES - 1))
    } else 0L
    val json = JSONObject().put("fails", fails).put("until", System.currentTimeMillis() + waitMs)
    writeAtomic(attemptsFile, json.toString().toByteArray())
    return (waitMs + 999) / 1000
  }

  private fun readAttempts(): JSONObject = try {
    JSONObject(String(attemptsFile.readBytes()))
  } catch (e: Exception) {
    JSONObject()
  }

  private fun keystoreKey(create: Boolean): SecretKey {
    val ks = KeyStore.getInstance(KEYSTORE).apply { load(null) }
    (ks.getKey(ALIAS, null) as? SecretKey)?.let { return it }
    if (!create) throw IllegalStateException("Vault key missing")
    val spec = KeyGenParameterSpec.Builder(
      ALIAS,
      KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
    )
      .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
      .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
      .setKeySize(256)
      .build()
    return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
      .apply { init(spec) }
      .generateKey()
  }

  // The provider picks the nonce (Keystore insists on it); it is stored in front.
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

  private fun derive(pin: String, salt: ByteArray, kdf: String, iterations: Int): ByteArray {
    if (kdf !in KDFS || iterations < 10_000) throw IllegalStateException("Unknown vault key format")
    val spec = PBEKeySpec(pin.toCharArray(), salt, iterations, 256)
    try {
      return SecretKeyFactory.getInstance(kdf).generateSecret(spec).encoded
    } finally {
      spec.clearPassword()
    }
  }

  // HmacSHA256 arrived in Android 8; older phones get SHA1 with more rounds.
  private fun kdfForDevice() = if (Build.VERSION.SDK_INT >= 26) {
    "PBKDF2WithHmacSHA256" to 210_000
  } else {
    "PBKDF2WithHmacSHA1" to 400_000
  }

  private fun checkPin(pin: String) {
    if (pin.length !in 4..8 || pin.any { it !in '0'..'9' }) {
      throw IllegalArgumentException("The PIN must be 4 to 8 digits")
    }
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
    const val FULL = "full"
    const val THUMB = "thumb"
    const val MAX_PHOTO_BYTES = 64 * 1024 * 1024L
    private const val FORMAT: Byte = 1
    private const val KEYSTORE = "AndroidKeyStore"
    private const val ALIAS = "potli_vault"
    private const val GCM = "AES/GCM/NoPadding"
    private const val NONCE_BYTES = 12
    private const val FREE_TRIES = 5
    private const val BASE_WAIT_MS = 30_000L
    private const val MAX_WAIT_MS = 60 * 60_000L
    private const val IDLE_MS = 2 * 60_000L
    private const val THUMB_SIDE = 360
    private const val VIEW_SIDE = 2048
    private val KEY_AAD = "potli-vault:key:v1".toByteArray()
    private val KDFS = setOf("PBKDF2WithHmacSHA256", "PBKDF2WithHmacSHA1")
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
