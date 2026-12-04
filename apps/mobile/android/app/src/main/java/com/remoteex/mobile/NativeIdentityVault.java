package com.remoteex.mobile;

import android.content.Context;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.system.Os;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.RandomAccessFile;
import java.nio.channels.FileLock;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.NoSuchFileException;
import java.nio.file.attribute.BasicFileAttributes;
import java.security.Key;
import java.security.KeyStore;
import java.security.SecureRandom;
import java.util.Arrays;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

// Separate native slot. No silent migration/reset of the browser identity.
// A Keystore AES key wraps the software Ed25519 seed. The signing seed is
// not claimed to be hardware-backed and only crosses trusted Java/JNI.
final class NativeIdentityVault {
    private static final String ALIAS = "com.remoteex.mobile.native-identity-wrap-v1";
    private static final byte[] MAGIC = { 'R', 'E', 'X', 1 };
    private static final byte[] AAD = "Remote EX/android/native-identity/v1".getBytes(StandardCharsets.UTF_8);
    private static final int SEED = 32, IV = 12, SEALED = SEED + 16, LENGTH = 4 + IV + SEALED;
    private final File directory;
    private final Path envelope;

    NativeIdentityVault(Context context) {
        directory = new File(context.getNoBackupFilesDir(), "native-identity-v1");
        envelope = new File(directory, "identity.bin").toPath();
    }

    private interface Work<T> { T run(KeyStore store) throws Exception; }

    private <T> T locked(Work<T> work) throws Exception {
        // A private file lock also serializes cooperating Activity/process instances.
        if (!directory.isDirectory() && !directory.mkdir() && !directory.isDirectory())
            throw new IllegalStateException("Native identity storage unavailable");
        if (Files.isSymbolicLink(directory.toPath())) throw new IllegalStateException("Invalid native identity directory");
        Path lockPath = new File(directory, "identity.lock").toPath();
        if (Files.isSymbolicLink(lockPath) || (Files.exists(lockPath, LinkOption.NOFOLLOW_LINKS)
                && !Files.isRegularFile(lockPath, LinkOption.NOFOLLOW_LINKS)))
            throw new IllegalStateException("Invalid native identity lock");
        try (RandomAccessFile file = new RandomAccessFile(lockPath.toFile(), "rw");
             FileLock lock = file.getChannel().tryLock()) {
            if (lock == null) throw new IllegalStateException("Native identity storage is busy");
            KeyStore store = KeyStore.getInstance("AndroidKeyStore");
            store.load(null);
            return work.run(store);
        }
    }

    private boolean exists() throws Exception {
        // Distinguish an absent record from an inaccessible or invalid
        // filesystem entry. The latter must never authorize new creation.
        try { Files.readAttributes(envelope, BasicFileAttributes.class, LinkOption.NOFOLLOW_LINKS); return true; }
        catch (NoSuchFileException absent) { return false; }
    }

    private SecretKey wrappingKey(KeyStore store) throws Exception {
        Key key = store.getKey(ALIAS, null);
        if (!(key instanceof SecretKey) || !"AES".equalsIgnoreCase(key.getAlgorithm()) || key.getEncoded() != null)
            throw new IllegalStateException("Native wrapping key unavailable");
        return (SecretKey)key;
    }

    private interface SeedWork<T>{ T run(byte[] seed) throws Exception; }
    private <T> T readLocked(KeyStore store,SeedWork<T> work) throws Exception {
        boolean file = exists(), key = store.containsAlias(ALIAS);
        if (!file && !key) return null;
        // Interrupted creation, invalidation or corruption is never treated
        // as empty. An explicit delete is required before creating again.
        if (!file || !key || !Files.isRegularFile(envelope, LinkOption.NOFOLLOW_LINKS)
                || Files.size(envelope) != LENGTH)
            throw new IllegalStateException("Native identity record incomplete");
        byte[] bytes = new byte[LENGTH], seed = null;
        try (FileInputStream in = new FileInputStream(envelope.toFile())) {
            int offset = 0;
            while (offset < LENGTH) {
                int n = in.read(bytes, offset, LENGTH - offset);
                if (n <= 0) throw new IllegalStateException("Native identity record truncated");
                offset += n;
            }
            if (in.read() != -1 || !Arrays.equals(Arrays.copyOf(bytes, MAGIC.length), MAGIC))
                throw new IllegalStateException("Invalid native identity record");
            Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
            cipher.init(Cipher.DECRYPT_MODE, wrappingKey(store), new GCMParameterSpec(128, bytes, MAGIC.length, IV));
            cipher.updateAAD(AAD);
            seed = cipher.doFinal(bytes, MAGIC.length + IV, SEALED);
            if (seed.length != SEED) throw new IllegalStateException("Invalid native identity seed");
            return work.run(seed);
        } finally {
            if (seed != null) Arrays.fill(seed, (byte)0);
            Arrays.fill(bytes, (byte)0);
        }
    }

    NativeIdentity.PublicInfo read() throws Exception {
        return locked(store -> readLocked(store,NativeIdentity::describe));
    }

    NativeIdentity.PublicInfo create(boolean confirmed) throws Exception {
        if (!confirmed) throw new IllegalStateException("Explicit native identity creation required");
        return locked(store -> {
            if (exists() || store.containsAlias(ALIAS)) throw new IllegalStateException("Native identity already exists or is incomplete");
            if (!NativeIdentity.available()) throw new IllegalStateException("Native crypto unavailable");
            byte[] seed = new byte[SEED], encrypted = null;
            File temporary = null;
            try {
                new SecureRandom().nextBytes(seed);
                NativeIdentity.PublicInfo expected = NativeIdentity.describe(seed);
                KeyGenerator generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
                generator.init(new KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                        .setKeySize(256).setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                        .setRandomizedEncryptionRequired(true).build());
                generator.generateKey();
                Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
                cipher.init(Cipher.ENCRYPT_MODE, wrappingKey(store));
                cipher.updateAAD(AAD);
                byte[] iv = cipher.getIV();
                encrypted = cipher.doFinal(seed);
                if (iv == null || iv.length != IV || encrypted.length != SEALED)
                    throw new IllegalStateException("Unexpected native identity envelope");
                temporary = File.createTempFile("identity-", ".tmp", directory);
                try (FileOutputStream out = new FileOutputStream(temporary)) {
                    out.write(MAGIC); out.write(iv); out.write(encrypted); out.getFD().sync();
                }
                // Android 8 SELinux may deny hard links even in private app
                // storage. All cooperating writers hold this same file lock;
                // recheck absence under the lock, then atomically rename
                // the synced temporary record within the private directory.
                // No claim against a malicious process already sharing our UID.
                if(exists())throw new IllegalStateException("Native identity appeared during creation");
                Os.rename(temporary.getAbsolutePath(),envelope.toString());
                NativeIdentity.PublicInfo persisted = readLocked(store,NativeIdentity::describe);
                if (persisted == null || !expected.deviceId.equals(persisted.deviceId)
                        || !expected.publicKey.equals(persisted.publicKey))
                    throw new IllegalStateException("Native identity persistence check failed");
                return persisted;
            } finally {
                Arrays.fill(seed, (byte)0);
                if (encrypted != null) Arrays.fill(encrypted, (byte)0);
                if (temporary != null) Files.deleteIfExists(temporary.toPath());
                // On error leave any orphaned wrapping key for explicit
                // recovery; never silently destroy or regenerate an identity.
            }
        });
    }

    // Only after explicit connection review on the official accountless
    // path. Never auto-replace an unreadable or incomplete identity.
    NativeIdentity.PublicInfo ensureForOfficialReview(boolean confirmed) throws Exception {
        if(!confirmed)throw new IllegalStateException("Explicit official connection review required");
        NativeIdentity.PublicInfo existing=read();
        return existing!=null?existing:create(true);
    }
    long startSession(NativeSession session,byte[] reviewedRequest,boolean confirmed) throws Exception {
        if(!confirmed)throw new IllegalStateException("Explicit native session review required");
        Long result=locked(store -> readLocked(store,seed -> session.begin(seed,reviewedRequest)));
        if(result==null||result<=0)throw new IllegalStateException("Native identity or route unavailable");
        return result;
    }

    void delete(boolean confirmed) throws Exception {
        if (!confirmed) throw new IllegalStateException("Explicit native identity removal required");
        locked(store -> {
            if (exists() && !Files.isRegularFile(envelope, LinkOption.NOFOLLOW_LINKS))
                throw new IllegalStateException("Invalid native identity record type");
            // Remove the wrapping key first. If interrupted the ciphertext
            // becomes unusable and must be explicitly removed, not reused.
            if (store.containsAlias(ALIAS)) store.deleteEntry(ALIAS);
            Files.deleteIfExists(envelope);
            return null;
        });
    }
}
