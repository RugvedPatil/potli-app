-- Locked potlis. The potli's data key is never stored, only two wrapped
-- copies: one by the passphrase (PBKDF2), one by a fingerprint-bound
-- Keystore key. `lock_id` is random and binds every encrypted piece to this
-- lock, so pieces cannot be moved between potlis.
CREATE TABLE potli_locks (
    potli_id     INTEGER PRIMARY KEY REFERENCES potlis(id) ON DELETE CASCADE,
    lock_id      BLOB NOT NULL,
    salt         BLOB NOT NULL,
    rounds       INTEGER NOT NULL,
    pass_wrapped BLOB NOT NULL,
    -- NULL after a fingerprint change, or after a restore on another phone.
    bio_wrapped  BLOB,
    locked_at    INTEGER NOT NULL
);

-- While a potli is locked its rows keep only id, potli, group and position;
-- every other field is inside `sealed`, and its pictures' bytes are ciphertext.
ALTER TABLE links ADD COLUMN sealed BLOB;
ALTER TABLE link_groups ADD COLUMN sealed BLOB;

-- vault_items (004) is left in place: the photo vault is replaced by locked
-- potlis, but dropping the table would not free any photo.
