package com.remoteex.mobile;

import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import org.json.JSONObject;

// Only the trusted native session owner calls this class; no WebView access.
// The Rust worker owns the reviewed single-use route and all signatures.
final class NativeSession {
    private static native long nativeStart(byte[] seed,byte[] review);
    private static native boolean nativeSend(long id,byte[] message);
    private static native int nativePoll(long id,byte[] output);
    private static native void nativeStop(long id);
    private long id;
    private boolean closed;
    private final byte[] buffer=new byte[65536];
    synchronized long begin(byte[] seed,byte[] review){
        if(closed||id!=0||!NativeIdentity.available())return 0;
        id=nativeStart(seed,review);return id;
    }
    synchronized void send(JSONObject command){
        if(id==0||!nativeSend(id,command.toString().getBytes(StandardCharsets.UTF_8)))throw new IllegalStateException("Native route command refused");
    }
    synchronized JSONObject poll() throws Exception{
        if(id==0)throw new IllegalStateException("Native route closed");
        int n=nativePoll(id,buffer);
        try{
            if(n<0||n>buffer.length)throw new IllegalStateException("Native route ended");
            return n==0?null:new JSONObject(new String(buffer,0,n,StandardCharsets.UTF_8));
        }finally{Arrays.fill(buffer,(byte)0);}
    }
    synchronized void stop(){closed=true;if(id!=0){nativeStop(id);id=0;}Arrays.fill(buffer,(byte)0);}
}
