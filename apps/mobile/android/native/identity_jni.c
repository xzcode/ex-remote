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

extern int64_t rex_android_session_start(const uint8_t *,size_t,const uint8_t *,size_t);
extern int32_t rex_android_session_send(int64_t,const uint8_t *,size_t);
extern int32_t rex_android_session_poll(int64_t,uint8_t *,size_t);
extern void rex_android_session_stop(int64_t);

JNIEXPORT jlong JNICALL
Java_com_remoteex_mobile_NativeSession_nativeStart(JNIEnv *env,jclass cls,jbyteArray seed,jbyteArray request){
    (void)cls;
    if(!seed||!request||(*env)->GetArrayLength(env,seed)!=32)return 0;
    jsize len=(*env)->GetArrayLength(env,request);if(len<=0||len>24576)return 0;
    uint8_t key[32]={0},body[24576]={0};
    (*env)->GetByteArrayRegion(env,seed,0,32,(jbyte*)key);
    (*env)->GetByteArrayRegion(env,request,0,len,(jbyte*)body);
    jlong result=0;
    if(!(*env)->ExceptionCheck(env))result=rex_android_session_start(key,32,body,(size_t)len);
    wipe(key,sizeof(key));wipe(body,sizeof(body));return result;
}
JNIEXPORT jboolean JNICALL
Java_com_remoteex_mobile_NativeSession_nativeSend(JNIEnv *env,jclass cls,jlong id,jbyteArray request){
    (void)cls;
    if(!request)return JNI_FALSE;
    jsize len=(*env)->GetArrayLength(env,request);if(len<=0||len>65536)return JNI_FALSE;
    uint8_t body[65536];
    (*env)->GetByteArrayRegion(env,request,0,len,(jbyte*)body);
    int ok=!(*env)->ExceptionCheck(env)&&rex_android_session_send(id,body,(size_t)len);
    wipe(body,(size_t)len);return ok?JNI_TRUE:JNI_FALSE;
}
JNIEXPORT jint JNICALL
Java_com_remoteex_mobile_NativeSession_nativePoll(JNIEnv *env,jclass cls,jlong id,jbyteArray out){
    (void)cls;
    if(!out||(*env)->GetArrayLength(env,out)!=65536)return -1;
    uint8_t body[65536];
    int32_t n=rex_android_session_poll(id,body,sizeof(body));
    if(n>0&&n<=65536)(*env)->SetByteArrayRegion(env,out,0,n,(jbyte*)body);
    wipe(body,sizeof(body));return n;
}
JNIEXPORT void JNICALL
Java_com_remoteex_mobile_NativeSession_nativeStop(JNIEnv *env,jclass cls,jlong id){
    (void)env;(void)cls;rex_android_session_stop(id);
}

// Trusted decoded video only; direct plane buffers and exact bounded output.
// This symbol is not a screen capture interface or a WebView bridge.
#include "video_convert.h"
JNIEXPORT jboolean JNICALL
Java_com_remoteex_mobile_NativeVideoView_nativeConvert(JNIEnv *env,jclass cls,
        jobject y,jint ys,jobject u,jint us,jobject v,jint vs,jintArray output){
    (void)cls;
    if(!y||!u||!v||!output||(*env)->GetArrayLength(env,output)!=REX_PIXELS)return JNI_FALSE;
    jlong yn=(*env)->GetDirectBufferCapacity(env,y),un=(*env)->GetDirectBufferCapacity(env,u),vn=(*env)->GetDirectBufferCapacity(env,v);
    if(yn<0||un<0||vn<0||yn>16777216||un>16777216||vn>16777216)return JNI_FALSE;
    const uint8_t *yp=(*env)->GetDirectBufferAddress(env,y),*up=(*env)->GetDirectBufferAddress(env,u),*vp=(*env)->GetDirectBufferAddress(env,v);
    if(!yp||!up||!vp)return JNI_FALSE;
    jint *pixels=(*env)->GetIntArrayElements(env,output,NULL);
    if(!pixels)return JNI_FALSE;
    int ok=rex_i420_to_argb(yp,(size_t)yn,ys,up,(size_t)un,us,vp,(size_t)vn,vs,(int32_t*)pixels,REX_PIXELS);
    (*env)->ReleaseIntArrayElements(env,output,pixels,ok?0:JNI_ABORT);
    return ok?JNI_TRUE:JNI_FALSE;
}
