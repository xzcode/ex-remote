package com.remoteex.mobile;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Bitmap;
import android.view.View;
import android.util.TypedValue;
import android.view.Gravity;
import android.net.Uri;
import android.net.http.SslError;
import android.os.Bundle;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.webkit.PermissionRequest;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.SslErrorHandler;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceError;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import org.json.JSONObject;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

// Outgoing-only controller: bundled assets under a fixed secure origin.
// No JavaScript bridge, external navigation, certificate bypass, capture,
// input injection on the phone, background services or implicit sessions.
public final class MainActivity extends Activity {
    private static final String HOST = "appassets.androidplatform.net";
    private static final String HOME = "https://" + HOST + "/mobile.html";
    private static Set<String> routes(String... values) {
        return Collections.unmodifiableSet(new HashSet<>(Arrays.asList(values)));
    }
    private static final Set<String> PAGES = routes("/", "/index.html", "/mobile.html", "/identity.html", "/view.html");
    private static final Set<String> ASSETS = routes("/mobile.js", "/identity.js", "/identity-page.js", "/view-page.js", "/view-session.js", "/crypto.js", "/ice-policy.js", "/input.js", "/touch.js", "/session-policy.js", "/connection-book.js", "/wasm-loader.js", "/capabilities.js", "/controller-ui.js", "/style.css", "/ex-brand.png", "/pkg/noise.js", "/pkg/noise_bg.wasm", "/view-config.json");
    private FrameLayout root;
    private WebView web;
    private Map<String,String> headers;
    private boolean resumed=false;
    @Override public void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        root = new FrameLayout(this);
        TypedValue background=new TypedValue();
        if(getTheme().resolveAttribute(android.R.attr.colorBackground,background,true)){
            root.setBackgroundColor(background.data);
        }
        root.setOnApplyWindowInsetsListener((v,insets) -> {
            v.setPadding(insets.getSystemWindowInsetLeft(),insets.getSystemWindowInsetTop(),insets.getSystemWindowInsetRight(),insets.getSystemWindowInsetBottom());
            return insets.consumeSystemWindowInsets();
        });
        setContentView(root);
    }
    private int dp(int value){return Math.round(value*getResources().getDisplayMetrics().density);}
    private Button nativeIdentityButton(){
        Button button=new Button(this);
        button.setText(R.string.native_identity_entry);
        button.setMinHeight(dp(48));
        button.setOnClickListener(v->{if(resumed&&!isFinishing()&&!isDestroyed())startActivity(new Intent(this,NativeIdentityActivity.class));});
        return button;
    }
    private Button nativeControllerButton(){
        Button button=new Button(this);
        button.setText(R.string.native_controller_entry);
        button.setMinHeight(dp(48));
        button.setOnClickListener(v->{if(resumed&&!isFinishing()&&!isDestroyed())startActivity(new Intent(this,NativeControllerActivity.class));});
        return button;
    }
    private void showNativeHome(){
        if(!resumed||isFinishing()||isDestroyed())return;
        root.removeAllViews();
        ScrollView scroll=new ScrollView(this);scroll.setFillViewport(true);
        LinearLayout panel=new LinearLayout(this);panel.setOrientation(LinearLayout.VERTICAL);
        panel.setPadding(dp(24),dp(24),dp(24),dp(24));panel.setGravity(Gravity.CENTER_VERTICAL);
        android.widget.ImageView logo=new android.widget.ImageView(this);
        logo.setImageResource(R.mipmap.ex_brand_launcher);
        panel.addView(logo,new LinearLayout.LayoutParams(dp(64),dp(64)));
        TextView title=new TextView(this);title.setText("EX Remote");title.setTextSize(24);panel.addView(title);
        TextView note=new TextView(this);note.setText(R.string.native_controller_notice);note.setTextSize(15);note.setPadding(0,dp(12),0,dp(16));panel.addView(note);
        Button webButton=new Button(this);webButton.setText(R.string.native_web_entry);webButton.setMinHeight(dp(48));
        webButton.setOnClickListener(v->start());
        for(Button b:new Button[]{nativeControllerButton(),nativeIdentityButton(),webButton})
            panel.addView(b,new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,ViewGroup.LayoutParams.WRAP_CONTENT));
        scroll.addView(panel,new ScrollView.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,ViewGroup.LayoutParams.WRAP_CONTENT));
        root.addView(scroll,new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,ViewGroup.LayoutParams.MATCH_PARENT));
    }
    private void error(int message) {
        // No WebView survives a failure. Recovery is an explicit local action
        // that opens the fixed landing page; it never reconnects a peer.
        if(!resumed||isFinishing()||isDestroyed())return;
        root.removeAllViews();
        ScrollView scroll=new ScrollView(this);
        scroll.setFillViewport(true);
        LinearLayout panel=new LinearLayout(this);
        panel.setOrientation(LinearLayout.VERTICAL);
        panel.setGravity(Gravity.CENTER_VERTICAL);
        panel.setPadding(dp(24),dp(24),dp(24),dp(24));
        TextView title=new TextView(this);
        title.setText("EX Remote");title.setTextSize(22);
        TextView label=new TextView(this);
        label.setText(message);label.setTextSize(16);
        label.setPadding(0,dp(12),0,dp(20));
        label.setAccessibilityLiveRegion(android.view.View.ACCESSIBILITY_LIVE_REGION_POLITE);
        Button retry=new Button(this);
        retry.setText(R.string.retry_controller);
        retry.setMinHeight(dp(48));
        retry.setOnClickListener(v->{if(resumed&&web==null)start();});
        panel.addView(title);
        panel.addView(label);
        panel.addView(retry,new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,ViewGroup.LayoutParams.WRAP_CONTENT));
        panel.addView(nativeIdentityButton(),new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,ViewGroup.LayoutParams.WRAP_CONTENT));
        panel.addView(nativeControllerButton(),new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,ViewGroup.LayoutParams.WRAP_CONTENT));
        scroll.addView(panel,new ScrollView.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,ViewGroup.LayoutParams.WRAP_CONTENT));
        root.addView(scroll,new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,ViewGroup.LayoutParams.MATCH_PARENT));
    }
    private void loadFailed(WebView source){
        // Defer destruction until the navigation callback has returned.
        root.post(()->{if(resumed&&web==source){destroyClient();error(R.string.load_failed);}});
    }
    private Map<String,String> loadHeaders() throws Exception {
        try(InputStream stream=getAssets().open("headers.json")){
            ByteArrayOutputStream buffer=new ByteArrayOutputStream();
            byte[] chunk=new byte[1024];int n;
            while((n=stream.read(chunk))!=-1){
                if(buffer.size()+n>8192)throw new IllegalStateException("Invalid asset header size");
                buffer.write(chunk,0,n);
            }
            JSONObject json=new JSONObject(new String(buffer.toByteArray(),StandardCharsets.UTF_8));
            Map<String,String> result=new HashMap<>();
            for(java.util.Iterator<String> it=json.keys();it.hasNext();){
                String name=it.next(),value=json.getString(name);
                if(value.contains("\r")||value.contains("\n"))throw new IllegalStateException("Invalid response header");
                result.put(name,value);
            }
            if(!result.containsKey("Content-Security-Policy"))throw new IllegalStateException("No CSP");
            return Collections.unmodifiableMap(result);
        }
    }
    private static boolean local(Uri u){
        return "https".equals(u.getScheme())&&HOST.equals(u.getHost())&&u.getPort()==-1&&u.getUserInfo()==null&&u.getEncodedQuery()==null&&u.getEncodedFragment()==null;
    }
    private static String route(Uri u){return local(u)?u.getEncodedPath():null;}
    private WebResourceResponse response(String type,int code,String reason,InputStream data){
        return new WebResourceResponse(type,(type.equals("application/wasm")||type.equals("image/png"))?null:"UTF-8",code,reason,headers,data);
    }
    private WebResourceResponse denied(){return response("text/plain",403,"Forbidden",new ByteArrayInputStream("Blocked".getBytes(StandardCharsets.UTF_8)));}
    private WebResourceResponse asset(WebResourceRequest req){
        String p=route(req.getUrl());
        if(p==null||!"GET".equals(req.getMethod())||(!PAGES.contains(p)&&!ASSETS.contains(p)))return denied();
        String name=p.equals("/")?"index.html":p.substring(1);
        String type=name.endsWith(".html")?"text/html":name.endsWith(".js")?"application/javascript":name.endsWith(".css")?"text/css":name.endsWith(".wasm")?"application/wasm":name.equals("ex-brand.png")?"image/png":"application/json";
        try{return response(type,200,"OK",getAssets().open(name));}catch(Exception e){return denied();}
    }
    private void start(){
        if(!resumed||isFinishing()||isDestroyed()||web!=null)return;
        try{headers=loadHeaders();}catch(Exception e){error(R.string.configuration_unavailable);return;}
        try{startClient();}
        catch(RuntimeException e){destroyClient();error(R.string.webview_unavailable);}
    }
    private void startClient(){
        final WebView w=new WebView(this);
        final LinearLayout nativeEntry=new LinearLayout(this);
        nativeEntry.setOrientation(LinearLayout.HORIZONTAL);
        nativeEntry.addView(nativeControllerButton(),new LinearLayout.LayoutParams(0,ViewGroup.LayoutParams.WRAP_CONTENT,1));
        nativeEntry.addView(nativeIdentityButton(),new LinearLayout.LayoutParams(0,ViewGroup.LayoutParams.WRAP_CONTENT,1));
        web=w;
        WebView.setWebContentsDebuggingEnabled(false);
        WebSettings settings=w.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setAllowFileAccessFromFileURLs(false);
        settings.setAllowUniversalAccessFromFileURLs(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        settings.setSupportMultipleWindows(false);
        settings.setJavaScriptCanOpenWindowsAutomatically(false);
        settings.setSafeBrowsingEnabled(true);
        settings.setMediaPlaybackRequiresUserGesture(false);
        settings.setGeolocationEnabled(false);
        w.setWebChromeClient(new WebChromeClient(){
            @Override public void onPermissionRequest(PermissionRequest request){request.deny();}
        });
        w.setWebViewClient(new WebViewClient(){
            @Override public void onPageStarted(WebView view,String url,Bitmap favicon){
                // The native identity entry is a landing-page action, not a
                // second toolbar over the actual full-screen remote viewer.
                nativeEntry.setVisibility(HOME.equals(url)?View.VISIBLE:View.GONE);
            }
            @Override public boolean shouldOverrideUrlLoading(WebView view,WebResourceRequest request){
                String p=route(request.getUrl());return !request.isForMainFrame()||p==null||!PAGES.contains(p);
            }
            @Override public WebResourceResponse shouldInterceptRequest(WebView view,WebResourceRequest request){return asset(request);}
            @Override public void onReceivedSslError(WebView view,SslErrorHandler handler,SslError error){handler.cancel();}
            @Override public void onReceivedError(WebView view,WebResourceRequest request,WebResourceError failure){
                if(request.isForMainFrame())loadFailed(view);
            }
            @Override public void onReceivedHttpError(WebView view,WebResourceRequest request,WebResourceResponse failure){
                if(request.isForMainFrame())loadFailed(view);
            }
            @Override public boolean onRenderProcessGone(WebView view,RenderProcessGoneDetail detail){
                if(web==view){destroyClient();error(R.string.renderer_stopped);}
                return true;
            }
        });
        w.setDownloadListener((url,agent,disposition,mime,size)->{});
        root.removeAllViews();
        LinearLayout shell=new LinearLayout(this);
        shell.setOrientation(LinearLayout.VERTICAL);
        shell.addView(nativeEntry,new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,ViewGroup.LayoutParams.WRAP_CONTENT));
        shell.addView(w,new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,0,1));
        root.addView(shell,new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,ViewGroup.LayoutParams.MATCH_PARENT));
        w.loadUrl(HOME);
    }
    private void destroyClient(){
        WebView w=web;web=null;
        if(w==null)return;
        if(w.getParent() instanceof ViewGroup)((ViewGroup)w.getParent()).removeView(w);
        root.removeAllViews();
        // A partially initialized or terminated renderer can reject these
        // calls. Detach it first and attempt destruction independently.
        try{w.stopLoading();}catch(RuntimeException ignored){}
        try{w.onPause();}catch(RuntimeException ignored){}
        // Do not conceal a failed destroy: normal Activity execution must
        // not continue as if cleanup succeeded.
        w.destroy();
        // Origin-local IndexedDB remains. No session is automatically restored.
    }
    @Override protected void onResume(){super.onResume();resumed=true;showNativeHome();}
    @Override protected void onPause(){resumed=false;destroyClient();super.onPause();}
    @Override protected void onDestroy(){resumed=false;destroyClient();super.onDestroy();}
    @Override public void onBackPressed(){
        if(web!=null){destroyClient();showNativeHome();return;}
        super.onBackPressed();
    }
}
