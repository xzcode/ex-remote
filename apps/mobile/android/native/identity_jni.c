// Thin fixed JNI adapter; never provides signing, networking, or file APIs.
#include <jni.h>
#include <stdint.h>
#include <stddef.h>

extern int32_t rex_android_public_info(const uint8_t *, size_t, uint8_t *, size_t);
extern int32_t rex_android_probe(void);

static void wipe(uint8_t *p, size_t len) {
    volatile uint8_t *v = p;
    while (len--) *v++ = 0;
}

JNIEXPORT jbyteArray JNICALL
Java_com_remoteex_mobile_NativeIdentity_nativePublicInfo(JNIEnv *env, jclass cls, jbyteArray input) {
    (void)cls;
    if (!input || (*env)->GetArrayLength(env, input) != 32) return NULL;
    uint8_t seed[32] = {0}, info[64] = {0};
    (*env)->GetByteArrayRegion(env, input, 0, 32, (jbyte *)seed);
    if ((*env)->ExceptionCheck(env)) { wipe(seed, sizeof(seed)); return NULL; }
    int ok = rex_android_public_info(seed, sizeof(seed), info, sizeof(info));
    wipe(seed, sizeof(seed));
    if (!ok) return NULL;
    jbyteArray result = (*env)->NewByteArray(env, 64);
    if (result) (*env)->SetByteArrayRegion(env, result, 0, 64, (const jbyte *)info);
    return result;
}

JNIEXPORT jboolean JNICALL
Java_com_remoteex_mobile_NativeIdentity_nativeProbe(JNIEnv *env, jclass cls) {
    (void)env; (void)cls;
    return rex_android_probe() == 1 ? JNI_TRUE : JNI_FALSE;
}
