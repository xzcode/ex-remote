package com.remoteex.mobile;

import android.app.Activity;
import android.app.AlertDialog;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

// An explicitly opened, foreground native identity workspace. No WebView,
// incoming control, remote registration, signing API or media session.
public final class NativeIdentityActivity extends Activity {
    static final int STATUS_ID = View.generateViewId();
    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private NativeIdentityVault vault;
    private TextView status, details;
    private Button create, remove, refresh;
    private boolean resumed, busy, destroyed, canCreate, canRemove;
    private AlertDialog confirmation;
    private int dp(int n) { return Math.round(n * getResources().getDisplayMetrics().density); }
    private TextView text(int resource, int size) {
        TextView v = new TextView(this); v.setText(resource); v.setTextSize(size); return v;
    }
    private Button button(int resource, View.OnClickListener click) {
        Button b = new Button(this); b.setText(resource); b.setMinHeight(dp(48)); b.setOnClickListener(click); return b;
    }
    private void add(LinearLayout panel, View v) {
        panel.addView(v, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
    }

    @Override public void onCreate(Bundle saved) {
        super.onCreate(saved);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        vault = new NativeIdentityVault(this);
        ScrollView scroll = new ScrollView(this); scroll.setFillViewport(true);
        LinearLayout panel = new LinearLayout(this); panel.setOrientation(LinearLayout.VERTICAL); panel.setPadding(dp(20),dp(18),dp(20),dp(18));
        ImageView logo = new ImageView(this); logo.setImageResource(R.mipmap.ex_brand_launcher); logo.setScaleType(ImageView.ScaleType.FIT_CENTER);
        LinearLayout.LayoutParams icon = new LinearLayout.LayoutParams(dp(48),dp(48)); icon.gravity = Gravity.START; panel.addView(logo, icon);
        add(panel, text(R.string.native_identity_title,22));
        TextView description = text(R.string.native_identity_notice,15); description.setPadding(0,dp(8),0,dp(16)); add(panel,description);
        status = text(R.string.native_identity_checking,16); status.setId(STATUS_ID); status.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE); add(panel,status);
        details = new TextView(this); details.setTextSize(14); details.setTextIsSelectable(true); details.setPadding(0,dp(8),0,dp(12)); add(panel,details);
        create = button(R.string.native_identity_create,v -> confirm(true)); add(panel,create);
        remove = button(R.string.native_identity_delete,v -> confirm(false)); add(panel,remove);
        refresh = button(R.string.native_identity_refresh,v -> run(0)); add(panel,refresh);
        add(panel,button(R.string.native_controller_entry,v -> {if(resumed&&!busy){startActivity(new android.content.Intent(this,NativeControllerActivity.class));finish();}}));
        add(panel,button(R.string.native_identity_back,v -> finish()));
        scroll.addView(panel,new ScrollView.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,ViewGroup.LayoutParams.WRAP_CONTENT));
        setContentView(scroll);
        controls();
    }

    private void controls() {
        create.setEnabled(resumed&&!busy&&canCreate); remove.setEnabled(resumed&&!busy&&canRemove); refresh.setEnabled(resumed&&!busy);
    }
    private void confirm(boolean creating) {
        if (!resumed || busy || (creating ? !canCreate : !canRemove) || confirmation != null) return;
        confirmation = new AlertDialog.Builder(this)
                .setTitle(creating ? R.string.native_identity_create : R.string.native_identity_delete)
                .setMessage(creating ? R.string.native_identity_create_confirm : R.string.native_identity_delete_confirm)
                .setNegativeButton(android.R.string.cancel,null)
                .setPositiveButton(android.R.string.ok,(dialog,which) -> { if(resumed&&!destroyed&&!busy) run(creating?1:2); })
                .create();
        confirmation.setOnDismissListener(d -> confirmation=null);
        confirmation.show();
    }

    private void run(int action) {
        if (!resumed || busy || destroyed) return;
        busy=true; canCreate=false; canRemove=false; status.setText(R.string.native_identity_checking); details.setText(""); controls();
        worker.execute(() -> {
            NativeIdentity.PublicInfo info=null;
            boolean ok=false, available=false;
            try {
                if (action==1) info=vault.create(true);
                else if (action==2) vault.delete(true);
                else info=vault.read();
                available=NativeIdentity.available();
                ok=true;
            } catch(Exception | LinkageError ignored) {
                // Never emit provider exception data, key bytes, or paths.
            }
            final NativeIdentity.PublicInfo result=info;
            final boolean success=ok, nativeReady=available;
            runOnUiThread(() -> {
                if(destroyed)return;
                busy=false;
                if(!resumed){status.setText(R.string.native_identity_checking);return;}
                if(!success){status.setText(R.string.native_identity_error); canRemove=true;}
                else if(result!=null){
                    status.setText(R.string.native_identity_ready); canRemove=true;
                    details.setText(getString(R.string.native_identity_device_id)+"\n"+result.deviceId+"\n\n"+getString(R.string.native_identity_public_key)+"\n"+result.publicKey);
                }else if(nativeReady){
                    status.setText(R.string.native_identity_empty); canCreate=true;
                }else status.setText(R.string.native_identity_unavailable);
                controls();
            });
        });
    }
    @Override protected void onResume(){super.onResume();resumed=true;if(!busy)run(0);else controls();}
    @Override protected void onPause(){
        resumed=false;
        if(confirmation!=null)confirmation.dismiss();
        canCreate=false;canRemove=false;details.setText("");controls();
        super.onPause();
    }
    @Override protected void onDestroy(){destroyed=true;worker.shutdown();super.onDestroy();}
}
