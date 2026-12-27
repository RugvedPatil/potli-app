package com.zenith.potli

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import androidx.annotation.RequiresApi
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.AEADBadTagException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.PBEKeySpec
import javax.crypto.spec.SecretKeySpec

/**
 * Keys for locked potlis. Only Android's own crypto.
 *
 * Each locked potli has a random 256-bit data key. Every piece of it (an
 * item's fields, a group, a picture) is AES-256-GCM encrypted with a fresh
 * nonce, bound to the potli's random lock id and the piece's tag, so pieces
 * cannot move between potlis or pose as another kind of piece.
 *
 * The data key is never stored. Two wrapped copies are:
 *  - by a key derived from the recovery passphrase (PBKDF2-HMAC-SHA256);
 *  - by a Keystore key the hardware only uses right after a strong
 *    fingerprint, for that one operation. Adding or removing a fingerprint
 *    voids it; the passphrase then opens the potli and makes a new one.
 *
 * An open potli's key lives here, in memory, until it closes: on leaving
 * the app, after a minute without a touch, or when asked. Closing wipes it.
 */
class Locks {
  private val random = SecureRandom()
  // Private copies only: callers may wipe theirs (see put()).
  private val keys = HashMap<Long, ByteArray>()
  @Volatile private var lastTouch = 0L

  /** True while Potli itself shows a system prompt: leaving for it is not leaving. */
  @Volatile var away = false

  class Created(val key: ByteArray, val lockId: ByteArray, val salt: ByteArray, val passWrapped: ByteArray)

  @Synchronized
  fun isOpen(potliId: Long): Boolean {
    expireIfIdle()
    return keys.containsKey(potliId)
  }

  @Synchronized
  fun anyOpen(): Boolean = keys.isNotEmpty()

  @Synchronized
  fun touch() {
    lastTouch = System.currentTimeMillis()
  }

  /** Wipes one potli's key, or every key with null. */
  @Synchronized
  fun close(potliId: Long?) {
    if (potliId == null) {
      keys.values.forEach { it.fill(0) }
      keys.clear()
    } else {
      keys.remove(potliId)?.fill(0)
    }
  }

  /** The lock is gone (turned off, potli deleted): its Keystore key too. */
  fun forget(potliId: Long) {
    close(potliId)
    deleteKeystoreKey(potliId)
  }

  /** Removes a Keystore key that was made but never used (a skipped prompt). */
  fun deleteKeystoreKey(potliId: Long) {
    val ks = KeyStore.getInstance(KEYSTORE).apply { load(null) }
    if (ks.containsAlias(alias(potliId))) ks.deleteEntry(alias(potliId))
  }

  /** True if the idle minute ran out and keys were wiped. */
  @Synchronized
  fun expireIfIdle(): Boolean {
    if (away || keys.isEmpty() || System.currentTimeMillis() - lastTouch <= IDLE_MS) return false
    close(null)
    return true
  }

  /** A new data key and its passphrase-wrapped copy. Slow on purpose (the rounds). */
  fun create(passphrase: CharArray, rounds: Int): Created {
    val key = ByteArray(32).also(random::nextBytes)
    val lockId = ByteArray(16).also(random::nextBytes)
    val salt = ByteArray(16).also(random::nextBytes)
    val passKey = derive(passphrase, salt, rounds)
    try {
      val wrapped = seal(SecretKeySpec(passKey, "AES"), key, aad(lockId, "key"))
      return Created(key, lockId, salt, wrapped)
    } finally {
      passKey.fill(0)
    }
  }

  /** Makes the potli's open key available. Takes a copy and wipes `key`. */
  @Synchronized
  fun put(potliId: Long, key: ByteArray) {
    keys.remove(potliId)?.fill(0)
    keys[potliId] = key.copyOf()
    key.fill(0)
    lastTouch = System.currentTimeMillis()
  }

  /** A copy of an open potli's key, for wrapping it again. Wipe it after. */
  @Synchronized
  fun copyKey(potliId: Long): ByteArray {
    expireIfIdle()
    return (keys[potliId] ?: throw IllegalStateException(LOCKED)).copyOf()
  }

  /**
   * A fresh fingerprint-bound Keystore key for this potli (replacing any
   * old one) and a cipher ready to wrap the data key once the prompt
   * approves it.
   */
  @RequiresApi(30)
  fun bioEncryptCipher(potliId: Long): Cipher {
    val ks = KeyStore.getInstance(KEYSTORE).apply { load(null) }
    if (ks.containsAlias(alias(potliId))) ks.deleteEntry(alias(potliId))
    val spec = KeyGenParameterSpec.Builder(
      alias(potliId),
      KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
    )
      .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
      .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
      .setKeySize(256)
      .setUserAuthenticationRequired(true)
      // 0: every use needs a fresh fingerprint, bound to that one operation.
      // Strong biometrics only: the phone's PIN is not this potli's secret.
      .setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
      // A new fingerprint voids the key; the passphrase is the way back in.
      .setInvalidatedByBiometricEnrollment(true)
      .build()
    val key: SecretKey = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
      .apply { init(spec) }
      .generateKey()
    return Cipher.getInstance(GCM).apply { init(Cipher.ENCRYPT_MODE, key) }
  }

  /** The approved cipher wraps the data key: nonce + ciphertext. */
  fun finishBio(cipher: Cipher, key: ByteArray, lockId: ByteArray): ByteArray {
    cipher.updateAAD(aad(lockId, "bio"))
    val iv = cipher.iv
    if (iv.size != NONCE_BYTES) throw IllegalStateException("Unexpected nonce size")
    return iv + cipher.doFinal(key)
  }

  /**
   * A cipher to unwrap the fingerprint copy, or null if this phone has no
   * key for it (restored elsewhere). Throws KeyPermanentlyInvalidatedException
   * after a fingerprint change.
   */
  fun bioDecryptCipher(potliId: Long, wrapped: ByteArray): Cipher? {
    val ks = KeyStore.getInstance(KEYSTORE).apply { load(null) }
    val key = ks.getKey(alias(potliId), null) as? SecretKey ?: return null
    if (wrapped.size < NONCE_BYTES + TAG_BYTES) throw AEADBadTagException("Too short")
    return Cipher.getInstance(GCM).apply {
      init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, wrapped, 0, NONCE_BYTES))
    }
  }

  fun openWithBio(potliId: Long, cipher: Cipher, wrapped: ByteArray, lockId: ByteArray) {
    cipher.updateAAD(aad(lockId, "bio"))
    put(potliId, cipher.doFinal(wrapped, NONCE_BYTES, wrapped.size - NONCE_BYTES))
  }

  /** Throws IllegalArgumentException(WRONG_PASSPHRASE) if it does not open. */
  fun openWithPass(
    potliId: Long,
    passphrase: CharArray,
    salt: ByteArray,
    rounds: Int,
    wrapped: ByteArray,
    lockId: ByteArray,
  ) {
    val passKey = derive(passphrase, salt, rounds)
    try {
      put(potliId, unseal(SecretKeySpec(passKey, "AES"), wrapped, aad(lockId, "key")))
    } catch (e: AEADBadTagException) {
      throw IllegalArgumentException(WRONG_PASSPHRASE)
    } finally {
      passKey.fill(0)
    }
  }

  fun seal(potliId: Long, lockId: ByteArray, tag: String, plain: ByteArray): ByteArray =
    seal(requireKey(potliId), plain, aad(lockId, piece(tag)))

  fun open(potliId: Long, lockId: ByteArray, tag: String, blob: ByteArray): ByteArray = try {
    unseal(requireKey(potliId), blob, aad(lockId, piece(tag)))
  } catch (e: AEADBadTagException) {
    throw IllegalStateException(DAMAGED)
  }

  private fun requireKey(potliId: Long): SecretKeySpec {
    val key = synchronized(this) {
      expireIfIdle()
      keys[potliId]?.copyOf() ?: throw IllegalStateException(LOCKED)
    }
    // SecretKeySpec copies the bytes, so the temporary copy can go.
    return SecretKeySpec(key, "AES").also { key.fill(0) }
  }

  private fun derive(passphrase: CharArray, salt: ByteArray, rounds: Int): ByteArray {
    if (rounds < MIN_ROUNDS) throw IllegalArgumentException("Too few rounds")
    val spec = PBEKeySpec(passphrase, salt, rounds, 256)
    try {
      return SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256").generateSecret(spec).encoded
    } finally {
      spec.clearPassword()
    }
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
    if (blob.size < NONCE_BYTES + TAG_BYTES) throw AEADBadTagException("Too short")
    val cipher = Cipher.getInstance(GCM)
    cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, blob, 0, NONCE_BYTES))
    cipher.updateAAD(aad)
    return cipher.doFinal(blob, NONCE_BYTES, blob.size - NONCE_BYTES)
  }

  companion object {
    const val LOCKED = "This potli is locked"
    const val WRONG_PASSPHRASE = "That passphrase does not open this potli"
    const val DAMAGED = "Part of this potli could not be decrypted"
    private const val KEYSTORE = "AndroidKeyStore"
    private const val GCM = "AES/GCM/NoPadding"
    private const val NONCE_BYTES = 12
    private const val TAG_BYTES = 16
    private const val IDLE_MS = 60_000L
    private const val MIN_ROUNDS = 600_000

    private fun alias(potliId: Long) = "potli_lock_$potliId"

    // Only the tags Rust sends; anything else is refused.
    private fun piece(tag: String) = when (tag) {
      "item", "group", "image" -> tag
      else -> throw IllegalArgumentException("Unknown piece")
    }

    private fun aad(lockId: ByteArray, what: String): ByteArray =
      "potli-lock:v1:${lockId.joinToString("") { "%02x".format(it) }}:$what".toByteArray()
  }
}
