package com.remoteex.mobile;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.View;
import android.view.ViewGroup;
import android.webkit.WebView;
import android.widget.Button;
import java.util.concurrent.Callable;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicReference;
import org.json.JSONArray;

// Separate test APK. Fixed offline probes only, no remote host or OS injection.
public final class OfflineSmoke extends Instrumentation {
    private static final String HOME = "https://appassets.androidplatform.net/mobile.html";
    private static final String IDENTITY = "https://appassets.androidplatform.net/identity.html";
    private String expectation="supported";
    private boolean lastSupported=false;
    private Bundle fixtureArgs;
    @Override public void onCreate(Bundle args) {
        super.onCreate(args);
        if(args!=null){expectation=args.getString("expectation","supported");fixtureArgs=new Bundle(args);}
        start();
    }
    private static void require(boolean ok, String message) {
        if (!ok) throw new AssertionError(message);
    }
    private <T> T main(Callable<T> work) throws Exception {
        AtomicReference<T> value = new AtomicReference<>();
        AtomicReference<Throwable> failure = new AtomicReference<>();
        runOnMainSync(() -> {
            try { value.set(work.call()); }
            catch (Throwable e) { failure.set(e); }
        });
        if (failure.get() != null) throw new IllegalStateException("UI-thread probe failed", failure.get());
        return value.get();
    }
    private static WebView findWeb(View v) {
        if (v instanceof WebView) return (WebView) v;
        if (v instanceof ViewGroup) {
            ViewGroup parent = (ViewGroup) v;
            for (int i = 0; i < parent.getChildCount(); i++) {
                WebView child = findWeb(parent.getChildAt(i));
                if (child != null) return child;
            }
        }
        return null;
    }
    private WebView web(Activity a) throws Exception {
        return main(() -> findWeb(a.findViewById(android.R.id.content)));
    }
    private static Button findRetry(View v,String label){
        if(v instanceof Button && label.contentEquals(((Button)v).getText()))return (Button)v;
        if(v instanceof ViewGroup){
            ViewGroup group=(ViewGroup)v;
            for(int i=0;i<group.getChildCount();i++){
                Button button=findRetry(group.getChildAt(i),label);
                if(button!=null)return button;
            }
        }
        return null;
    }
    private WebView recoverBlockedPage(Activity a,WebView old) throws Exception {
        // Test-only navigation to a deliberately absent same-origin path.
        // The production asset allowlist must return 403 and detach the WebView.
        main(()->{old.loadUrl("https://appassets.androidplatform.net/offline-test-not-allowed.html");return null;});
        until(()->web(a)==null && main(()->findRetry(a.findViewById(android.R.id.content),a.getString(R.string.retry_controller))!=null),15,
            "Blocked main page did not show native recovery");
        main(()->{
            Button retry=findRetry(a.findViewById(android.R.id.content),a.getString(R.string.retry_controller));
            require(retry!=null&&retry.isEnabled(),"Manual recovery unavailable");
            require(retry.performClick(),"Manual recovery action failed");return null;
        });
        WebView fresh=landing(a);
        require(fresh!=old,"Recovery reused failed WebView");
        progress("native_recovery_verified");
        return fresh;
    }
    private Activity launch() {
        Intent i = new Intent(Intent.ACTION_MAIN);
        i.setClassName(getTargetContext().getPackageName(), "com.remoteex.mobile.MainActivity");
        i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
        return startActivitySync(i);
    }
    private void until(Callable<Boolean> condition, int seconds, String message) throws Exception {
        long end = SystemClock.elapsedRealtime() + seconds * 1000L;
        while (SystemClock.elapsedRealtime() < end) {
            if (Boolean.TRUE.equals(condition.call())) return;
            SystemClock.sleep(150);
        }
        throw new AssertionError(message);
    }
    private String js(WebView w, String source) throws Exception {
        CountDownLatch done = new CountDownLatch(1);
        AtomicReference<String> raw = new AtomicReference<>();
        main(() -> {
            w.evaluateJavascript(source, value -> { raw.set(value); done.countDown(); });
            return null;
        });
        require(done.await(3, TimeUnit.SECONDS), "WebView probe callback timed out");
        return raw.get();
    }
    private String string(WebView w, String source) throws Exception {
        return new JSONArray("[" + js(w, source) + "]").optString(0, "");
    }
    private boolean yes(WebView w, String source) throws Exception {
        return "true".equals(js(w, source));
    }
    private void openWeb(Activity a) throws Exception {
        require(web(a)==null,"Native home initialized WebView");
        main(()->{
            Button button=findRetry(a.findViewById(android.R.id.content),a.getString(R.string.native_web_entry));
            require(button!=null&&button.isEnabled()&&button.performClick(),"Explicit WebView entry unavailable");return null;
        });
    }
    private WebView landing(Activity a) throws Exception {
        until(() -> {
            WebView w = web(a);
            return w != null && HOME.equals(main(w::getUrl));
        }, 20, "Bundled landing page did not load");
        WebView w = web(a);
        until(() -> yes(w, "Boolean(document.querySelector('#mobile-policy') && document.querySelector('#mobile-policy').textContent.includes('Identity management is local only.'))"),
            40, "Offline configuration or capability page did not settle");
        // Inspect the real bundled same-origin PNG after the landing settles.
        // This check also runs after native failure recovery and relaunch.
        until(() -> yes(w, "Boolean(document.querySelector('.product-mark img')?.complete && document.querySelector('.product-mark img')?.naturalWidth>0 && document.querySelector('.product-mark img')?.currentSrc==='https://appassets.androidplatform.net/ex-brand.png')"),
            12, "Approved brand image did not decode in the native WebView");
        require(main(() -> "EX Remote".contentEquals(a.getApplicationInfo().loadLabel(a.getPackageManager()))), "Installed application label mismatch");
        progress("brand_asset_verified");
        require(yes(w, "isSecureContext && location.origin==='https://appassets.androidplatform.net' && document.querySelector('#mobile-connect').hidden"), "Offline origin/connect gate failed");
        require(yes(w, "document.querySelectorAll('#mobile-checks li').length===6"), "Capability report incomplete");
        String report=string(w, "Array.from(document.querySelectorAll('#mobile-checks li'),e=>e.dataset.capability+':'+e.dataset.pass+':'+e.dataset.code).join(' ')");
        require(report.matches("[A-Za-z0-9_: -]{1,600}"),"Invalid capability report shape");
        PackageInfo provider=main(WebView::getCurrentWebViewPackage);
        String version=provider==null?"unavailable":String.valueOf(provider.versionName).replaceAll("[^A-Za-z0-9._-]","_");
        if(version.length()>80)version=version.substring(0,80);
        android.util.Log.i("RemoteEXOfflineSmoke","WebView version="+version+" "+report);
        lastSupported=yes(w, "document.querySelectorAll('#mobile-checks li[data-pass=true]').length===6");
        if(!lastSupported){
            // A separately labelled legacy refusal test, not a successful
            // controller runtime. Only accept the actual known missing API.
            int major=0;
            try{major=Integer.parseInt(version.split("\\.")[0]);}catch(Exception ignored){}
            require("legacy".equals(expectation)&&major>0&&major<137&&
                report.equals("secure:true:ok ed25519:false:NotSupportedError wasm:true:ok storage:true:ok_storage_only webrtc:true:ok pointer:true:ok"),
                "WebView "+version+" missing capabilities: "+report);
            require(yes(w, "document.querySelector('#mobile-status').dataset.state==='unsupported' && document.querySelector('#mobile-status').textContent.includes('137 or newer')"),
                "Legacy WebView update guidance missing");
        }
        require(main(() -> !w.getSettings().getAllowFileAccess() &&
                            !w.getSettings().getAllowContentAccess() &&
                            !w.getSettings().getJavaScriptCanOpenWindowsAutomatically()),
            "WebView file or popup policy changed");
        return w;
    }
    private void navigate(WebView w, String url) throws Exception {
        main(() -> { w.loadUrl(url); return null; });
        until(() -> url.equals(main(w::getUrl)) &&
                    yes(w, "Boolean(document.querySelector('#identity-status'))"), 20,
            "Identity page unavailable");
        until(() -> yes(w, "['idle','verified','error','unsupported'].includes(document.querySelector('#identity-status').dataset.state)"), 20,
            "Identity status did not settle");
    }
    private String identity(WebView w) throws Exception {
        until(() -> yes(w, "document.querySelector('#identity-status').dataset.state==='verified' || document.querySelector('#identity-status').dataset.state==='error'"), 20,
            "Identity operation timed out");
        require(yes(w, "document.querySelector('#identity-status').dataset.state==='verified'"),
            "Identity generation or stored key proof failed");
        String value = string(w, "document.querySelector('#device-id').value");
        require(value.matches("[0-9a-f]{64}") && !value.matches("0+"), "Invalid local public fingerprint");
        return value;
    }
    private void rejects(Callable<?> attempt,String message) throws Exception {
        boolean refused=false;
        try{attempt.call();}catch(Exception expected){refused=true;}
        require(refused,message);
    }
    private void nativeIdentitySmoke() throws Exception {
        // Disposable test APK only. Never replace or delete a preexisting
        // native identity; all mutations below target this test's own seed.
        require(NativeIdentity.available(),"JNI library or offline native crypto probe failed");
        NativeIdentityVault vault=new NativeIdentityVault(getTargetContext());
        require(vault.read()==null,"Expected unused native test slot");
        rejects(()->vault.create(false),"Unconfirmed native identity created");
        NativeIdentity.PublicInfo first=vault.create(true);
        require(first.deviceId.matches("[0-9a-f]{64}")&&first.publicKey.matches("[0-9a-f]{64}"),"Native public metadata invalid");
        require(first.deviceId.equals(vault.read().deviceId),"Native identity read changed");
        rejects(()->vault.create(true),"Existing native identity overwritten");
        rejects(()->{vault.delete(false);return null;},"Unconfirmed native identity deleted");
        java.nio.file.Path path=new java.io.File(getTargetContext().getNoBackupFilesDir(),"native-identity-v1/identity.bin").toPath();
        require(java.nio.file.Files.size(path)==64,"Native encrypted envelope length invalid");
        byte[] original=java.nio.file.Files.readAllBytes(path),changed=original.clone();
        changed[changed.length-1]^=1;
        java.nio.file.Files.write(path,changed);
        try{
            rejects(vault::read,"Tampered native ciphertext accepted");
            rejects(()->vault.create(true),"Corrupt native identity was regenerated");
        }finally{java.nio.file.Files.write(path,original);}
        require(first.deviceId.equals(new NativeIdentityVault(getTargetContext()).read().deviceId),"Native identity failed authenticated reload");
        // Orphaned Keystore alias after interrupted creation is not empty.
        java.nio.file.Path parked=path.resolveSibling("test-parked.bin");
        java.nio.file.Files.move(path,parked);
        try{
            rejects(vault::read,"Missing native envelope treated as empty");
            rejects(()->vault.create(true),"Existing wrapping key silently replaced");
        }finally{java.nio.file.Files.move(parked,path);}
        require(first.deviceId.equals(vault.read().deviceId),"Native identity changed after orphan refusal");
        // Open the actual native Activity without initializing WebView.
        Intent intent=new Intent(getTargetContext(),NativeIdentityActivity.class);
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
        Activity activity=startActivitySync(intent);
        try{
            until(()->main(()->{
                android.widget.TextView status=activity.findViewById(NativeIdentityActivity.STATUS_ID);
                return status!=null&&activity.getString(R.string.native_identity_ready).contentEquals(status.getText());
            }),20,"Native identity Activity did not verify stored identity");
            require(web(activity)==null,"Native identity workspace unexpectedly contains WebView");
        }finally{main(()->{activity.finish();return null;});}
        until(()->main(activity::isDestroyed),15,"Native identity Activity did not close");
        require(first.deviceId.equals(vault.read().deviceId),"Native identity did not survive Activity lifecycle");
        vault.delete(true);
        require(vault.read()==null,"Explicit native identity removal failed");
        NativeIdentity.PublicInfo next=vault.create(true);
        require(!first.deviceId.equals(next.deviceId),"Native identity not regenerated after explicit deletion");
        vault.delete(true);
        require(vault.read()==null,"Native test slot not empty");
        boolean denied=false;
        try{vault.ensureForOfficialReview(false);}catch(IllegalStateException expected){denied=true;}
        require(denied&&vault.read()==null,"Official identity creation without review");
        NativeIdentity.PublicInfo automatic=vault.ensureForOfficialReview(true);
        require(automatic.deviceId.equals(vault.ensureForOfficialReview(true).deviceId),"Official review changed existing local identity");
        vault.delete(true);
        require(vault.read()==null,"Native test slot not empty after official identity test");
        progress("native_identity_vault_verified");
        Activity home=launch();
        try {
            require(web(home)==null,"Native launcher constructed WebView");
            require(main(()->findRetry(home.findViewById(android.R.id.content),home.getString(R.string.native_controller_entry))!=null),"Native controller entry unavailable");
        }finally{main(()->{home.finish();return null;});}
        until(()->main(home::isDestroyed),15,"Native launcher did not close");
        Intent viewer=new Intent(getTargetContext(),NativeControllerActivity.class);
        viewer.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK|Intent.FLAG_ACTIVITY_CLEAR_TASK);
        Activity nativeViewer=startActivitySync(viewer);
        try{
            require(web(nativeViewer)==null,"Native controller constructed WebView");
            require(main(()->findRetry(nativeViewer.findViewById(android.R.id.content),nativeViewer.getString(R.string.native_controller_connect))!=null),"Native controller setup unavailable");
            progress("native_controller_entry_verified");
            NativeRtcSmoke.run(nativeViewer,this);
            progress("native_media_verified");
        }finally{main(()->{nativeViewer.finish();return null;});}
        until(()->main(nativeViewer::isDestroyed),15,"Native controller did not close");
        progress("native_identity_verified");
    }
    private void progress(String stage) { android.util.Log.i("RemoteEXOfflineSmoke", "stage="+stage); }
    private boolean fullSmoke() throws Exception {
        progress("first_launch");
        Activity a = launch();
        String saved;
        try {
            openWeb(a);
            WebView first = landing(a);
            if(!lastSupported){
                first=recoverBlockedPage(a,first);
                require(!lastSupported,"Legacy recovery unexpectedly enabled unsupported capabilities");
                progress("legacy_identity_refusal");
                navigate(first, IDENTITY);
                require(yes(first, "document.querySelector('#identity-status').dataset.state==='unsupported' && document.querySelector('#identity-create').disabled && !document.querySelector('#device-id').value && document.querySelector('#identity-support').textContent.includes('NotSupportedError')"), "Legacy identity creation not blocked");
                js(first, "document.querySelector('#identity-create').click(); true");
                require(yes(first, "!document.querySelector('#device-id').value && document.querySelector('#identity-create').disabled"), "Legacy identity unexpectedly created");
                return false;
            }
            progress("capabilities_verified");
            navigate(first, IDENTITY);
            require(yes(first, "document.querySelector('#identity-status').dataset.state==='idle'"), "Expected fresh test installation");
            require(yes(first, "!document.querySelector('#identity-create').disabled"), "Identity create unavailable");
            js(first, "document.querySelector('#identity-create').click(); true");
            saved = identity(first);
            progress("identity_created");
            first=recoverBlockedPage(a,first);
            require(lastSupported,"Recovered WebView lost required capabilities");
            navigate(first,IDENTITY);
            require(saved.equals(identity(first)),"Native recovery replaced the enrolled identity");
            // Ordinary foreground transition, not a fabricated lifecycle callback.
            main(() -> {
                Intent home = new Intent(Intent.ACTION_MAIN);
                home.addCategory(Intent.CATEGORY_HOME);
                home.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                a.startActivity(home);
                return null;
            });
            until(() -> web(a) == null, 15, "Background retained the WebView");
            progress("background_destroyed");
        } finally {
            main(() -> { if (!a.isFinishing()) a.finish(); return null; });
        }
        until(() -> main(a::isDestroyed), 15, "Previous activity not destroyed");
        progress("relaunch");
        Activity b = launch();
        try {
            openWeb(b);
            WebView second = landing(b);
            navigate(second, IDENTITY);
            require(saved.equals(identity(second)), "Private identity did not survive activity recreation");
            progress("identity_persisted");
            require(yes(second, "document.querySelector('#identity-create').disabled"), "Existing identity can be overwritten");
            js(second, "document.querySelector('#identity-confirm').click();document.querySelector('#identity-delete').click();true");
            until(() -> yes(second, "document.querySelector('#identity-status').dataset.state==='idle' && !document.querySelector('#device-id').value"), 20,
                "Explicit identity deletion did not complete");
            main(() -> { second.loadUrl(HOME); return null; });
            landing(b);
            progress("identity_deleted_and_offline_ready");
        } finally {
            main(() -> { if (!b.isFinishing()) b.finish(); return null; });
        }
        return true;
    }
    @Override public void onStart() {
        Bundle result = new Bundle();
        try {
            if("route-enroll".equals(expectation)){
                String evidence=new NativeRouteSmoke(this).enroll();
                result.putString("stream","\n"+evidence+"\n");finish(Activity.RESULT_OK,result);return;
            }
            if("route-control".equals(expectation)){
                new NativeRouteSmoke(this).run(fixtureArgs);
                result.putString("stream","\nPASS EX REMOTE ANDROID ROUTED CONTROL: real native Activity, WSS/Noise/SDP/DTLS, rendered desktop synthetic media, authorized input and confirmed release\n");
                finish(Activity.RESULT_OK,result);return;
            }
            require("legacy".equals(expectation)||"supported".equals(expectation)||"native".equals(expectation)||"native32".equals(expectation),"Invalid runtime expectation");
            if("native32".equals(expectation))require(!android.os.Process.is64Bit(),"Expected actual 32-bit process");
            nativeIdentitySmoke();
            if("native".equals(expectation)||"native32".equals(expectation)){
                result.putString("stream","\nPASS EX REMOTE ANDROID NATIVE IDENTITY: actual JNI, Keystore persistence, tamper refusal and explicit deletion; native local VP8/DTLS/Surface/data-channel fixture passed; no WebView or physical host\n");
                finish(Activity.RESULT_OK,result);return;
            }
            boolean supported=fullSmoke();
            result.putString("stream", supported
                ? "\nPASS REMOTE EX ANDROID OFFLINE RUNTIME: installed WebView, secure origin, crypto/WASM capabilities, persistent identity, native failure recovery, background destruction, fresh landing, explicit deletion\n"
                : "\nPASS REMOTE EX ANDROID LEGACY REFUSAL: known missing Ed25519; connection and identity creation blocked; native failure recovery verified; controller unavailable\n");
            finish(Activity.RESULT_OK, result);
        } catch (Throwable e) {
            result.putString("stream", "\nFAIL REMOTE EX ANDROID OFFLINE RUNTIME: " + e.getClass().getSimpleName() + ": " + e.getMessage() + "\n");
            finish(Activity.RESULT_CANCELED, result);
        }
    }
}
