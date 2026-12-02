package com.remoteex.mobile;

// Native-only identity metadata and fixed offline crypto probe. Never a
// WebView bridge, generic signer, private key exporter or network entrypoint.
final class NativeIdentity {
    private static final boolean LOADED;
    static {
        boolean ok = false;
        try { System.loadLibrary("remote_ex_android"); ok = true; }
        catch (LinkageError ignored) {}
        LOADED = ok;
    }
    private static native byte[] nativePublicInfo(byte[] seed);
    private static native boolean nativeProbe();

    static boolean available() {
        return LOADED && nativeProbe();
    }

    static final class PublicInfo {
        final String publicKey;
        final String deviceId;
        private PublicInfo(byte[] bytes) {
            if (bytes == null || bytes.length != 64) throw new IllegalStateException("Native identity metadata unavailable");
            publicKey = hex(bytes, 0);
            deviceId = hex(bytes, 32);
        }
        private static String hex(byte[] bytes, int offset) {
            char[] chars = new char[64];
            String alphabet = "0123456789abcdef";
            for (int i = 0; i < 32; i++) {
                int value = bytes[offset + i] & 255;
                chars[2 * i] = alphabet.charAt(value >>> 4);
                chars[2 * i + 1] = alphabet.charAt(value & 15);
            }
            return new String(chars);
        }
    }

    static PublicInfo describe(byte[] seed) {
        if (!LOADED || seed == null || seed.length != 32) throw new IllegalStateException("Native identity unavailable");
        return new PublicInfo(nativePublicInfo(seed));
    }

    private NativeIdentity() {}
}
