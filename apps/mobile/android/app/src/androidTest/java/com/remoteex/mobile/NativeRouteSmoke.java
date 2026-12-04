package com.remoteex.mobile;

import android.app.Activity;
import android.app.Instrumentation;
import android.content.Context;
import android.content.Intent;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.accessibility.AccessibilityNodeInfo;
import android.widget.Button;
import android.widget.CheckBox;
import android.widget.EditText;
import android.widget.TextView;
import java.nio.charset.StandardCharsets;
import java.util.Base64;
import java.util.List;
import java.util.concurrent.Callable;
import java.util.concurrent.atomic.AtomicReference;

// Separate instrumentation APK; restricted to a newly enrolled disposable
// identity and a loopback WSS fixture. Never captures or injects host OS input.
// All connection/input actions use the production Activity and consent UI.
final class NativeRouteSmoke {
    private final Instrumentation test;
    NativeRouteSmoke(Instrumentation test){this.test=test;}
    private static void require(boolean condition,String error){if(!condition)throw new AssertionError(error);}
    private <T> T ui(Callable<T> work)throws Exception{
        AtomicReference<T> value=new AtomicReference<>();AtomicReference<Throwable> error=new AtomicReference<>();
        test.runOnMainSync(()->{try{value.set(work.call());}catch(Throwable e){error.set(e);}});
        if(error.get()!=null)throw new IllegalStateException("Native fixture UI action failed",error.get());
        return value.get();
    }
    private void until(Callable<Boolean> predicate,int seconds,String error)throws Exception{
        long end=SystemClock.elapsedRealtime()+1000L*seconds;
        while(SystemClock.elapsedRealtime()<end){if(Boolean.TRUE.equals(predicate.call()))return;SystemClock.sleep(100);}
        throw new AssertionError(error);
    }
    private static <T extends View> T view(Activity a,String tag,Class<T> type){
        View v=a.findViewById(android.R.id.content).findViewWithTag(tag);
        require(type.isInstance(v),"Missing native fixture control "+tag);return type.cast(v);
    }
    private void click(Activity a,String tag)throws Exception{
        ui(()->{Button b=view(a,tag,Button.class);require(b.isEnabled()&&b.isShown()&&b.performClick(),"Native action unavailable "+tag);return null;});
    }
    private boolean label(Activity a,String tag,int resource)throws Exception{
        return ui(()->a.getString(resource).contentEquals(view(a,tag,TextView.class).getText()));
    }
    private void key(Activity a,int code,boolean down)throws Exception{
        ui(()->{require(a.dispatchKeyEvent(new KeyEvent(down?KeyEvent.ACTION_DOWN:KeyEvent.ACTION_UP,code)),"Native key was not accepted");return null;});
    }
    private long pressed;
    private void pointer(Activity a,int action)throws Exception{
        ui(()->{
            NativeVideoView v=view(a,"native_video",NativeVideoView.class);
            require(v.isShown()&&v.getWidth()>0&&v.getHeight()>0,"Native renderer unavailable");
            long now=SystemClock.uptimeMillis();if(action==MotionEvent.ACTION_DOWN||pressed==0)pressed=now;
            MotionEvent e=MotionEvent.obtain(pressed,now,action,v.getWidth()/2f,v.getHeight()/2f,0);
            try{require(v.dispatchTouchEvent(e),"Native pointer event not accepted");}finally{e.recycle();}
            if(action==MotionEvent.ACTION_UP||action==MotionEvent.ACTION_CANCEL)pressed=0;
            return null;
        });
    }
    // Accessibility confirmation exercises the actual AlertDialog, rather
    // than exposing a test-only direct connection call in the app.
    private boolean confirm(Activity a)throws Exception{
        AccessibilityNodeInfo root=test.getUiAutomation().getRootInActiveWindow();
        if(root==null)return false;
        List<AccessibilityNodeInfo> nodes=root.findAccessibilityNodeInfosByText(a.getString(android.R.string.ok));
        try{
            for(AccessibilityNodeInfo node:nodes)
                if(node.isEnabled()&&node.isClickable()&&a.getString(android.R.string.ok).contentEquals(node.getText()))
                    return node.performAction(AccessibilityNodeInfo.ACTION_CLICK);
            return false;
        }finally{for(AccessibilityNodeInfo node:nodes)node.recycle();root.recycle();}
    }
    String enroll()throws Exception{
        NativeIdentityVault vault=new NativeIdentityVault(test.getTargetContext());
        require(vault.read()==null,"Refusing to overwrite an existing native identity");
        NativeIdentity.PublicInfo info=vault.create(true);
        require(info.publicKey.matches("[0-9a-f]{64}")&&info.deviceId.matches("[0-9a-f]{64}"),"Invalid public enrollment data");
        return "ANDROID_ROUTE_ENROLL "+info.deviceId+" "+info.publicKey;
    }
    void run(Bundle args)throws Exception{
        String endpoint=args.getString("endpoint",""),server=args.getString("server",""),host=args.getString("host",""),expected=args.getString("device",""),encoded=args.getString("ca",""),pem;
        require(endpoint.matches("wss://127\\.0\\.0\\.1:[1-9][0-9]{0,4}/v1/ws")&&server.matches("[0-9a-f]{64}")&&host.matches("[0-9a-f]{64}")&&expected.matches("[0-9a-f]{64}")&&encoded.length()>0&&encoded.length()<=22000,"Invalid isolated route fixture configuration");
        pem=new String(Base64.getDecoder().decode(encoded),StandardCharsets.UTF_8);
        require(pem.length()<=16384&&pem.startsWith("-----BEGIN CERTIFICATE-----")&&!pem.contains("PRIVATE KEY"),"Invalid fixture CA");
        NativeIdentityVault vault=new NativeIdentityVault(test.getTargetContext());
        NativeIdentity.PublicInfo info=vault.read();
        require(info!=null&&expected.equals(info.deviceId),"Unexpected native fixture identity");
        Context ctx=test.getTargetContext();
        Intent intent=new Intent(ctx,NativeControllerActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK|Intent.FLAG_ACTIVITY_CLEAR_TASK);
        Activity a=test.startActivitySync(intent);
        try{
            ui(()->{
                require(!view(a,"native_custom_server",CheckBox.class).isChecked(),"Official profile is not selected by default");
                require(BuildConfig.OFFICIAL_URL.contentEquals(view(a,"native_controller_endpoint",EditText.class).getText()),"Missing built-in official endpoint");
                require(view(a,"native_password_code",EditText.class).isShown(),"Official device code field unavailable");
                view(a,"native_custom_server",CheckBox.class).setChecked(true);
                view(a,"native_controller_endpoint",EditText.class).setText(endpoint);
                view(a,"native_controller_server",EditText.class).setText(server);
                view(a,"native_controller_host",EditText.class).setText(host);
                view(a,"native_controller_ca",EditText.class).setText(pem);
                view(a,"native_controller_control",CheckBox.class).setChecked(true);
                // No implicit connection, no default STUN or TURN.
                return null;
            });
            click(a,"native_controller_connect");
            until(()->confirm(a),8,"Native review confirmation unavailable");
            until(()->{
                String state=ui(()->view(a,"native_status",TextView.class).getText().toString());
                String failed=a.getString(R.string.native_controller_failed);
                if(state.startsWith(failed)){
                    String code=state.substring(failed.length()).trim();
                    // Only print the bounded stage/code added by the native
                    // UI; do not echo arbitrary screen or provider text.
                    if(!code.matches("[a-z_]{1,32}/[a-z_]{1,32}"))code="unknown/rejected";
                    throw new AssertionError("Native route failed at "+code);
                }
                return a.getString(R.string.native_controller_connected).equals(state);
            },70,"Native routed fixture did not show verified video");
            android.util.Log.i("RemoteEXOfflineSmoke","stage=android_route_rendered");
            // Input must remain inactive after host approval until the user
            // explicitly enables it. The pre-activation key is not consumed.
            require(label(a,"native_controller_enable",R.string.native_controller_enable),"Native input activated implicitly");
            ui(()->{a.dispatchKeyEvent(new KeyEvent(KeyEvent.ACTION_DOWN,KeyEvent.KEYCODE_A));a.dispatchKeyEvent(new KeyEvent(KeyEvent.ACTION_UP,KeyEvent.KEYCODE_A));return null;});
            until(()->ui(()->view(a,"native_controller_enable",Button.class).isEnabled()&&a.hasWindowFocus()),3,"Native input not ready");
            click(a,"native_controller_enable");
            require(label(a,"native_controller_enable",R.string.native_controller_disable),"Native input activation failed");
            key(a,KeyEvent.KEYCODE_CTRL_LEFT,true);key(a,KeyEvent.KEYCODE_A,true);key(a,KeyEvent.KEYCODE_A,false);key(a,KeyEvent.KEYCODE_CTRL_LEFT,false);
            // The inert host has a precise packet/held-input expectation.
            // Tap the approved display, scroll using the visible toolbar,
            // then keep A and a second left press held through disable.
            click(a,"native_controller_keyboard");SystemClock.sleep(200);
            pointer(a,MotionEvent.ACTION_DOWN);pointer(a,MotionEvent.ACTION_UP);click(a,"native_controller_down");
            click(a,"native_controller_keyboard");SystemClock.sleep(200);
            pointer(a,MotionEvent.ACTION_DOWN);key(a,KeyEvent.KEYCODE_A,true);
            SystemClock.sleep(1100);
            click(a,"native_controller_enable");
            require(label(a,"native_controller_enable",R.string.native_controller_enable),"Native explicit input disable failed");
            android.util.Log.i("RemoteEXOfflineSmoke","stage=android_route_input_disabled");
            click(a,"native_controller_stop");
            until(()->label(a,"native_status",R.string.native_controller_confirmed),10,"Native host-confirmed disconnect unavailable");
            require(ui(()->!view(a,"native_video",NativeVideoView.class).isShown()),"Native video remained visible after disconnect");
            android.util.Log.i("RemoteEXOfflineSmoke","stage=android_route_host_confirmed");
        }finally{
            ui(()->{if(!a.isFinishing())a.finish();return null;});
            until(()->ui(a::isDestroyed),15,"Native routed Activity did not close");
            NativeIdentity.PublicInfo saved=vault.read();
            require(saved!=null&&expected.equals(saved.deviceId),"Native session changed fixture identity");
            vault.delete(true);
        }
    }
}
