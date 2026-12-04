package com.remoteex.mobile;

import android.app.Activity;
import android.app.AlertDialog;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.widget.*;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.function.Supplier;
import org.json.*;
import org.webrtc.*;

// Native outgoing controller only. No WebView, phone capture, recording,
// automatic reconnect, clipboard, file access, or background service.
public final class NativeControllerActivity extends Activity {
    private static final byte[] READY=ascii("remote-ex-routed-test/ready/v1"),READY_ACK=ascii("remote-ex-routed-test/ready-ack/v1"),
        STOP=ascii("remote-ex-routed-test/stop/v1"),ACK=ascii("remote-ex-routed-test/released/v1"),
        HEARTBEAT=ascii("remote-ex-routed/heartbeat/v1"),NEXT=ascii("remote-ex-view/next/v1");
    private static byte[] ascii(String s){return s.getBytes(StandardCharsets.US_ASCII);}
    private static final int WAIT_OFFER=0,WAIT_SIGNED=1,WAIT_ICE=2,WAIT_DTLS=3,WAIT_GEOMETRY=4,WAIT_ACK=5,LIVE=6,STOPPING=7,CLOSING=8;
    private final Handler main=new Handler(Looper.getMainLooper());
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private LinearLayout root,form,toolbar,keys;
    private ScrollView keyDock;
    private EditText endpoint,server,host,stun,turn,ca,deviceCode,connectionPassword;
    private CheckBox control,relay,passwordMode,customServer;
    private LinearLayout serverFields,pinnedFields,passwordFields;
    private TextView status;
    private Button connect,stop,input,next,keyboard,rightClick,scrollUp,scrollDown;
    private NativeVideoView renderer;
    private boolean foreground,destroyed;
    private AlertDialog reviewDialog;
    private Attempt current;
    private int dp(int n){return Math.round(n*getResources().getDisplayMetrics().density);}
    private static long now(){return SystemClock.elapsedRealtime();}
    private void add(LinearLayout parent,View child){parent.addView(child,new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,ViewGroup.LayoutParams.WRAP_CONTENT));}
    private Button button(int label,View.OnClickListener listener){Button b=new Button(this);b.setText(label);b.setTag(getResources().getResourceEntryName(label));b.setMinHeight(dp(48));b.setOnClickListener(listener);return b;}
    private EditText field(LinearLayout parent,int label,boolean address,int max){
        TextView title=new TextView(this);title.setText(label);add(parent,title);
        EditText v=new EditText(this);v.setSingleLine(true);v.setFilters(new android.text.InputFilter[]{new android.text.InputFilter.LengthFilter(max)});
        v.setInputType(android.text.InputType.TYPE_CLASS_TEXT|(address?android.text.InputType.TYPE_TEXT_VARIATION_URI:android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS));
        v.setSaveEnabled(false);v.setTag(getResources().getResourceEntryName(label));
        add(parent,v);return v;
    }
    @Override public void onCreate(Bundle state){
        super.onCreate(state);getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        root=new LinearLayout(this);root.setOrientation(LinearLayout.VERTICAL);root.setPadding(dp(10),dp(8),dp(10),dp(8));
        status=new TextView(this);status.setTag("native_status");status.setTextSize(16);status.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        add(root,status);
        ScrollView scroll=new ScrollView(this);form=new LinearLayout(this);form.setOrientation(LinearLayout.VERTICAL);scroll.addView(form);
        TextView note=new TextView(this);note.setText(R.string.native_controller_notice);note.setPadding(0,dp(8),0,dp(12));add(form,note);
        customServer=new CheckBox(this);customServer.setText(R.string.native_custom_server);customServer.setTag("native_custom_server");add(form,customServer);
        serverFields=new LinearLayout(this);serverFields.setOrientation(LinearLayout.VERTICAL);add(form,serverFields);
        endpoint=field(serverFields,R.string.native_controller_endpoint,true,512);
        server=field(serverFields,R.string.native_controller_server,false,64);
        passwordMode=new CheckBox(this);passwordMode.setText(R.string.native_password_mode);passwordMode.setTag("native_password_mode");add(serverFields,passwordMode);
        pinnedFields=new LinearLayout(this);pinnedFields.setOrientation(LinearLayout.VERTICAL);add(form,pinnedFields);
        host=field(pinnedFields,R.string.native_controller_host,false,64);
        passwordFields=new LinearLayout(this);passwordFields.setOrientation(LinearLayout.VERTICAL);add(form,passwordFields);
        deviceCode=field(passwordFields,R.string.native_password_code,false,32);
        connectionPassword=field(passwordFields,R.string.native_password_secret,false,256);
        connectionPassword.setInputType(android.text.InputType.TYPE_CLASS_TEXT|android.text.InputType.TYPE_TEXT_VARIATION_PASSWORD);
        connectionPassword.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
        passwordFields.setVisibility(View.GONE);
        passwordMode.setOnCheckedChangeListener((b,checked)->{
            pinnedFields.setVisibility(checked?View.GONE:View.VISIBLE);
            passwordFields.setVisibility(checked?View.VISIBLE:View.GONE);
            connectionPassword.getText().clear();
        });
        stun=field(serverFields,R.string.native_controller_stun,true,512);
        turn=field(serverFields,R.string.native_controller_turn,true,512);
        ca=field(serverFields,R.string.native_controller_ca,false,16384);
        ca.setSingleLine(false);ca.setMinLines(3);ca.setMaxLines(6);
        ca.setInputType(android.text.InputType.TYPE_CLASS_TEXT|android.text.InputType.TYPE_TEXT_FLAG_MULTI_LINE|android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        relay=new CheckBox(this);relay.setText(R.string.native_controller_relay);add(serverFields,relay);
        customServer.setOnCheckedChangeListener((b,checked)->selectServer(checked));
        selectServer(false);
        control=new CheckBox(this);control.setText(R.string.native_controller_control);control.setTag("native_controller_control");add(form,control);
        connect=button(R.string.native_controller_connect,v->review());add(form,connect);
        add(form,button(R.string.native_identity_entry,v->{if(current==null&&foreground)startActivity(new android.content.Intent(this,NativeIdentityActivity.class));}));
        add(form,button(R.string.native_identity_back,v->finish()));
        root.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));scroll.setTag("setup");
        toolbar=new LinearLayout(this);toolbar.setOrientation(LinearLayout.HORIZONTAL);
        stop=button(R.string.native_controller_stop,v->{Attempt a=current;if(a!=null)a.requestStop();});
        input=button(R.string.native_controller_enable,v->{Attempt a=current;if(a!=null)a.toggleInput();});
        next=button(R.string.native_controller_next,v->{Attempt a=current;if(a!=null)a.switchView();});
        keyboard=button(R.string.native_controller_keyboard,v->{Attempt a=current;if(a!=null&&a.enabled&&!a.drag&&a.held.isEmpty()){a.lastPoint=null;keyDock.setVisibility(keyDock.getVisibility()==View.VISIBLE?View.GONE:View.VISIBLE);}});
        for(Button b:new Button[]{stop,input,next,keyboard})toolbar.addView(b,new LinearLayout.LayoutParams(0,-2,1));
        add(root,toolbar);
        renderer=new NativeVideoView(this);renderer.setTag("native_video");renderer.setFocusable(true);renderer.setFocusableInTouchMode(true);
        renderer.setOnTouchListener((v,e)->current!=null&&current.touch(e));root.addView(renderer,new LinearLayout.LayoutParams(-1,0,1));
        renderer.addOnLayoutChangeListener((v,l,t,r,b,ol,ot,or,ob)->{if(current!=null&&current.drag&&(r-l!=or-ol||b-t!=ob-ot))current.disableInput();});
        keys=new LinearLayout(this);keys.setOrientation(LinearLayout.VERTICAL);
        LinearLayout tools=new LinearLayout(this);
        rightClick=button(R.string.native_controller_right,v->{Attempt a=current;if(a!=null)a.clickRight();});
        scrollUp=button(R.string.native_controller_up,v->{Attempt a=current;if(a!=null)a.scroll(-120);});
        scrollDown=button(R.string.native_controller_down,v->{Attempt a=current;if(a!=null)a.scroll(120);});
        for(Button b:new Button[]{rightClick,scrollUp,scrollDown})tools.addView(b,new LinearLayout.LayoutParams(0,-2,1));add(keys,tools);
        // Small native HID keyboard; physical keyboards also use dispatchKeyEvent.
        // No IME/text injection, macros, saved key sequences or clipboard.
        for(String row:new String[]{"1234567890","QWERTYUIOP","ASDFGHJKL","ZXCVBNM"}){
            LinearLayout line=new LinearLayout(this);
            for(char ch:row.toCharArray()){
                final int usage=ch>='A'?4+ch-'A':ch=='0'?39:30+ch-'1';
                Button b=new Button(this);b.setText(String.valueOf(ch));b.setMinHeight(dp(44));b.setMinWidth(0);b.setPadding(0,0,0,0);b.setAllCaps(false);
                b.setOnClickListener(v->{Attempt a=current;if(a!=null)a.tapKey(usage);});
                line.addView(b,new LinearLayout.LayoutParams(0,-2,1));
            }add(keys,line);
        }
        LinearLayout special=new LinearLayout(this);
        for(int[] pair:new int[][]{{R.string.native_key_tab,43},{R.string.native_key_space,44},{R.string.native_key_backspace,42},{R.string.native_key_enter,40},{R.string.native_key_escape,41}}){
            final int key=pair[1];Button b=button(pair[0],v->{Attempt a=current;if(a!=null)a.tapKey(key);});b.setMinWidth(0);b.setPadding(0,0,0,0);special.addView(b,new LinearLayout.LayoutParams(0,-2,1));
        }add(keys,special);
        keyDock=new ScrollView(this);keyDock.addView(keys);
        int dockHeight=Math.min(dp(220),getResources().getDisplayMetrics().heightPixels/3);
        root.addView(keyDock,new LinearLayout.LayoutParams(-1,dockHeight));
        root.setOnApplyWindowInsetsListener((v,insets)->{
            v.setPadding(dp(10)+insets.getSystemWindowInsetLeft(),dp(8)+insets.getSystemWindowInsetTop(),
                dp(10)+insets.getSystemWindowInsetRight(),dp(8)+insets.getSystemWindowInsetBottom());
            return insets.consumeSystemWindowInsets();
        });
        setContentView(root);showSetup(R.string.native_controller_idle);
    }
    private void selectServer(boolean custom){
        if(current!=null||reviewDialog!=null)return;
        connectionPassword.getText().clear();deviceCode.getText().clear();host.getText().clear();
        endpoint.setText(custom?"":BuildConfig.OFFICIAL_URL);
        server.setText(custom?"":BuildConfig.OFFICIAL_SERVER_ID);
        stun.setText(custom?"":BuildConfig.OFFICIAL_STUN);
        turn.setText(custom?"":BuildConfig.OFFICIAL_TURN);
        ca.getText().clear();relay.setChecked(false);passwordMode.setChecked(!custom);
        pinnedFields.setVisibility(custom?View.VISIBLE:View.GONE);
        passwordFields.setVisibility(custom?View.GONE:View.VISIBLE);
        serverFields.setVisibility(custom?View.VISIBLE:View.GONE);
    }
    private void showSetup(int text){
        status.setText(text);View setup=root.findViewWithTag("setup");setup.setVisibility(View.VISIBLE);
        toolbar.setVisibility(View.GONE);renderer.setVisibility(View.GONE);keyDock.setVisibility(View.GONE);connect.setEnabled(foreground);
    }
    private void showAttempt(){
        root.findViewWithTag("setup").setVisibility(View.GONE);toolbar.setVisibility(View.VISIBLE);renderer.setVisibility(View.VISIBLE);
        keyDock.setVisibility(View.GONE);input.setEnabled(false);next.setEnabled(false);keyboard.setEnabled(false);stop.setEnabled(true);
    }
    private static Object nullable(String v){return v.isEmpty()?JSONObject.NULL:v;}
    private String value(EditText e){return e.getText().toString().trim();}
    private static String sha256(String text) throws java.security.NoSuchAlgorithmException {
        byte[] hash=java.security.MessageDigest.getInstance("SHA-256").digest(text.getBytes(StandardCharsets.UTF_8));
        StringBuilder out=new StringBuilder(64);
        for(byte b:hash)out.append(String.format(Locale.ROOT,"%02x",b&255));
        return out.toString();
    }
    private void review(){
        if(!foreground||current!=null||reviewDialog!=null)return;
        String url=value(endpoint),s=value(server),h=value(host),st=value(stun),tu=value(turn),pem=value(ca);
        final boolean official=!customServer.isChecked();
        final boolean passwordAccess=official||passwordMode.isChecked();
        if(official&&(!url.equals(BuildConfig.OFFICIAL_URL)||!s.equals(BuildConfig.OFFICIAL_SERVER_ID)||!st.equals(BuildConfig.OFFICIAL_STUN)||!tu.equals(BuildConfig.OFFICIAL_TURN)||!pem.isEmpty())){status.setText(R.string.native_controller_invalid);return;}
        if(passwordAccess)h=value(deviceCode).replace(" ","").replace("-","").toLowerCase(Locale.ROOT);
        String secret=passwordAccess?connectionPassword.getText().toString():null;
        byte[] secretCheck=secret==null?new byte[0]:secret.getBytes(StandardCharsets.UTF_8);
        boolean validSecret=!passwordAccess||(secretCheck.length>=12&&secretCheck.length<=256&&!secret.chars().anyMatch(Character::isISOControl));
        Arrays.fill(secretCheck,(byte)0);
        if(!url.startsWith("wss://")||!url.endsWith("/v1/ws")||!s.matches("[0-9a-f]{64}")||
            !(passwordAccess?h.matches("[0-9a-f]{20}"):h.matches("[0-9a-f]{64}"))||!validSecret||relay.isChecked()&&tu.isEmpty()){
            status.setText(R.string.native_controller_invalid);return;
        }
        final boolean allow=control.isChecked(),force=relay.isChecked();
        try{
            JSONObject ice=new JSONObject().put("stun",nullable(st)).put("turn",nullable(tu)).put("relay_only",force);
            JSONObject req=new JSONObject().put("url",url).put("server",s).put("host",h).put("control",allow).put("ice",ice).put("confirmed",true).put("ca_pem",nullable(pem));
            if(passwordAccess)req.put("password",secret);
            byte[] request=req.toString().getBytes(StandardCharsets.UTF_8);
            if(request.length>24576||pem.getBytes(StandardCharsets.UTF_8).length>16384||
                !pem.isEmpty()&&(!pem.startsWith("-----BEGIN CERTIFICATE-----")||!pem.endsWith("-----END CERTIFICATE-----")||pem.contains("PRIVATE KEY"))){
                Arrays.fill(request,(byte)0);status.setText(R.string.native_controller_invalid);return;
            }
            String trust=official?getString(R.string.native_official_trust):pem.isEmpty()?getString(R.string.native_controller_public_ca):
                getString(R.string.native_controller_private_ca)+"\nSHA-256: "+sha256(pem);

            String scope=getString(allow?R.string.native_controller_control:R.string.native_controller_view);
            String details=getString(passwordAccess?R.string.native_password_review:R.string.native_controller_review)+"\n\n"+url+"\n"+getString(R.string.native_controller_server)+": "+s+"\n"+getString(passwordAccess?R.string.native_password_code:R.string.native_controller_host)+": "+h+"\n"+scope+"\n"+getString(R.string.native_controller_stun)+": "+st+"\n"+getString(R.string.native_controller_turn)+": "+tu+"\n"+(force?getString(R.string.native_controller_relay):"");
            details+="\n\n"+trust;
            final boolean[] handed={false};
            reviewDialog=new AlertDialog.Builder(this).setTitle(R.string.native_controller_connect).setMessage(details).setNegativeButton(android.R.string.cancel,null)
                .setPositiveButton(android.R.string.ok,(d,w)->{if(foreground&&current==null){handed[0]=true;connectionPassword.getText().clear();begin(request,allow,force,official);}}).create();
            reviewDialog.setOnDismissListener(d->{reviewDialog=null;if(!handed[0])Arrays.fill(request,(byte)0);});reviewDialog.show();
            reviewDialog.getButton(AlertDialog.BUTTON_POSITIVE).setTag("native_review_confirm");
        }catch(JSONException|java.security.NoSuchAlgorithmException e){status.setText(R.string.native_controller_invalid);}
    }
    private void begin(byte[] request,boolean allow,boolean force,boolean official){
        Attempt a=new Attempt(allow,force);current=a;showAttempt();status.setText(R.string.native_controller_connecting);
        worker.execute(()->{
            boolean ok=false;
            try{NativeIdentityVault vault=new NativeIdentityVault(this);if(official)vault.ensureForOfficialReview(true);vault.startSession(a.route,request,true);ok=true;}catch(Exception|LinkageError ignored){}finally{Arrays.fill(request,(byte)0);}
            boolean success=ok;
            main.post(()->{if(!a.active()){a.route.stop();return;}if(!success)a.fail();else a.loop();});
        });
    }
    @Override protected void onResume(){super.onResume();foreground=true;if(current==null)connect.setEnabled(true);}
    @Override protected void onPause(){
        foreground=false;connectionPassword.getText().clear();if(reviewDialog!=null)reviewDialog.dismiss();if(current!=null)current.end(R.string.native_controller_disconnected,true);
        connect.setEnabled(false);super.onPause();
    }
    @Override protected void onDestroy(){destroyed=true;if(current!=null)current.end(R.string.native_controller_disconnected,true);worker.shutdown();super.onDestroy();}
    @Override public void onWindowFocusChanged(boolean focus){super.onWindowFocusChanged(focus);if(!focus&&current!=null)current.disableInput();}
    @Override public boolean dispatchKeyEvent(KeyEvent event){
        Attempt a=current;if(a!=null&&a.enabled){
            int code=NativeInput.usage(event.getKeyCode());
            if(code!=0){if(event.getAction()==KeyEvent.ACTION_UP||event.getRepeatCount()==0)a.physicalKey(code,event.getAction());return true;}
        }return super.dispatchKeyEvent(event);
    }
    @Override public void onBackPressed(){if(current!=null){current.requestStop();return;}super.onBackPressed();}

    private final class Attempt {
        final NativeSession route=new NativeSession();
        final boolean allow,force;
        final long start=now();
        int phase=WAIT_OFFER,count=1,gx,gy,gw,gh;
        long deadline=start+100000,liveAt,lastHeartbeat,lastStats,lastMove,rateStart,lastSwitch;
        int rate;boolean statsPending,gathered,iceSent,enabled,drag,gotLayout,hostAck,ended;
        volatile boolean renderAllowed=false,rendered=false;volatile long frameAt=0;
        String localFp,remoteFp;String[] mids;
        NativeInput encoder;
        final Set<Integer> held=new HashSet<>();
        final ArrayList<IceCandidate> candidates=new ArrayList<>();
        final AtomicInteger pendingMessages=new AtomicInteger();
        PeerConnectionFactory factory;PeerConnection pc;DataChannel dc;VideoTrack video;
        VideoSink sink;
        Attempt(boolean allow,boolean force){this.allow=allow;this.force=force;}
        boolean active(){return current==this&&!ended&&foreground&&!destroyed;}
        void dispatch(Runnable task){main.post(()->{if(active())try{task.run();}catch(RuntimeException|LinkageError e){fail();}});}
        String phaseCode(){
            switch(phase){
                case WAIT_OFFER:return "authenticate";
                case WAIT_SIGNED:return "local_sdp";
                case WAIT_ICE:return "ice";
                case WAIT_DTLS:return "dtls";
                case WAIT_GEOMETRY:return "geometry";
                case WAIT_ACK:return "host_ready";
                case LIVE:return "live";
                case STOPPING:return "stop";
                case CLOSING:return "close";
                default:return "unknown";
            }
        }
        void fail(){fail(phaseCode(),"rejected");}
        void fail(String stage,String reason){
            if(current!=this||ended)return;
            // Diagnostic output contains fixed local stage and reason tokens
            // only, never raw provider errors, SDP, candidates or credentials.
            String safeStage=stage.matches("[a-z_]{1,32}")?stage:"unknown";
            String safeReason=reason.matches("[a-z_]{1,32}")?reason:"rejected";
            end(R.string.native_controller_failed,true);
            status.setText(getString(R.string.native_controller_failed)+"\n"+safeStage+"/"+safeReason);
        }
        void command(JSONObject json){route.send(json);}
        JSONObject type(String t){try{return new JSONObject().put("type",t);}catch(JSONException e){throw new IllegalStateException(e);}}
        void loop(){
            if(!active())return;
            try{
                for(int i=0;i<8;i++){JSONObject event=route.poll();if(event==null)break;event(event);if(!active())return;}
                long t=now();if(phase!=LIVE&&t>=deadline){fail(phaseCode(),"timeout");return;}
                if(phase==WAIT_DTLS&&statsPending&&t-lastStats>3000){fail();return;}
                if(phase==WAIT_DTLS&&t-lastStats>=350&&!statsPending&&pc!=null&&dc!=null&&pc.connectionState()==PeerConnection.PeerConnectionState.CONNECTED&&dc.state()==DataChannel.State.OPEN)readStats();
                if(phase==LIVE){
                    if(t-lastHeartbeat>=400){send(HEARTBEAT);lastHeartbeat=t;}
                    if(frameAt==0||!rendered?t-liveAt>2500:t-frameAt>2500){fail();return;}
                    input.setEnabled(allow&&rendered&&frameAt>0&&t-frameAt<1000);
                    if(enabled&&(!hasWindowFocus()||!input.isEnabled()))disableInput();
                    if(statsPending&&t-lastStats>2000){fail();return;}if(t-lastStats>=500&&!statsPending)readStats();
                }
                if(active())main.postDelayed(this::loop,40);
            }catch(Exception|LinkageError e){fail();}
        }
        void event(JSONObject e) throws Exception{
            switch(e.getString("type")){
                case "offer":
                    require(phase==WAIT_OFFER);encoder=new NativeInput(e.getString("session"));prepare(e.getString("sdp"),e.getJSONObject("config"));break;
                case "signed":
                    require(phase==WAIT_SIGNED);localFp=e.getString("local");remoteFp=e.getString("remote");phase=WAIT_ICE;deadline=now()+25000;sendIce();break;
                case "ice":
                    require(phase==WAIT_ICE&&iceSent);JSONArray items=e.getJSONArray("items");require(items.length()>0&&items.length()<=128);
                    for(int i=0;i<items.length();i++){JSONObject item=items.getJSONObject(i);String candidate=item.getString("candidate");int line=item.getInt("mline");require(line>=0&&line<=1);if(!candidate.isEmpty())require(pc.addIceCandidate(new IceCandidate(mids[line],line,candidate)));}
                    phase=WAIT_DTLS;deadline=now()+22000;break;
                case "ready":
                    require(phase==WAIT_GEOMETRY);JSONObject g=e.getJSONObject("geometry");
                    gx=g.getInt("x");gy=g.getInt("y");gw=g.getInt("width");gh=g.getInt("height");count=g.getInt("count");
                    require(gx>=0&&gy>=0&&gw>=2&&gh>=2&&gx+gw<=960&&gy+gh<=540&&count>=1&&count<=4&&(!allow||count==1));
                    phase=WAIT_ACK;deadline=now()+45000;send(READY);break;
                case "ended":
                    require(phase==CLOSING);end(R.string.native_controller_confirmed,false);break;
                case "failed":fail(e.getString("stage"),e.getString("reason"));break;
                default:throw new IllegalStateException("Unexpected native event");
            }
        }
        void require(boolean ok){if(!ok)throw new IllegalStateException("Native media gate failed");}
        void prepare(String offer,JSONObject config) throws Exception{
            ArrayList<String> mediaIds=new ArrayList<>();
            for(String line:offer.split("\\r?\\n"))if(line.startsWith("a=mid:"))mediaIds.add(line.substring(6));
            require(mediaIds.size()==2&&!mediaIds.get(0).equals(mediaIds.get(1))&&!mediaIds.get(0).isEmpty()&&!mediaIds.get(1).isEmpty());
            mids=mediaIds.toArray(new String[0]);
            PeerConnectionFactory.initialize(PeerConnectionFactory.InitializationOptions.builder(NativeControllerActivity.this).createInitializationOptions());
            PeerConnectionFactory.Options opts=new PeerConnectionFactory.Options();opts.disableNetworkMonitor=true;
            factory=PeerConnectionFactory.builder().setOptions(opts).setVideoDecoderFactory(new SoftwareVideoDecoderFactory()).createPeerConnectionFactory();
            List<PeerConnection.IceServer> servers=new ArrayList<>();
            if(!config.isNull("stun")&&!force)servers.add(PeerConnection.IceServer.builder(config.getString("stun").replace("://",":")).createIceServer());
            if(!config.isNull("turn")){JSONObject t=config.getJSONObject("turn");servers.add(PeerConnection.IceServer.builder(t.getString("url").replace("://",":")).setUsername(t.getString("username")).setPassword(t.getString("password")).createIceServer());}
            PeerConnection.RTCConfiguration cfg=new PeerConnection.RTCConfiguration(servers);
            cfg.sdpSemantics=PeerConnection.SdpSemantics.UNIFIED_PLAN;cfg.bundlePolicy=PeerConnection.BundlePolicy.MAXBUNDLE;cfg.iceTransportsType=force?PeerConnection.IceTransportsType.RELAY:PeerConnection.IceTransportsType.ALL;
            pc=factory.createPeerConnection(cfg,new PeerConnection.Observer(){
                public void onSignalingChange(PeerConnection.SignalingState v){}
                public void onIceConnectionChange(PeerConnection.IceConnectionState v){if(v==PeerConnection.IceConnectionState.FAILED||v==PeerConnection.IceConnectionState.DISCONNECTED||v==PeerConnection.IceConnectionState.CLOSED)dispatch(()->fail());}
                public void onIceConnectionReceivingChange(boolean v){}
                public void onIceGatheringChange(PeerConnection.IceGatheringState v){if(v==PeerConnection.IceGatheringState.COMPLETE)dispatch(()->{gathered=true;sendIce();});}
                public void onIceCandidate(IceCandidate c){dispatch(()->{require(!iceSent&&c.sdpMLineIndex>=0&&c.sdpMLineIndex<=1&&candidates.size()<128);if(!c.sdp.isEmpty())candidates.add(c);});}
                public void onIceCandidatesRemoved(IceCandidate[] c){if(c.length>0)dispatch(()->fail());}
                public void onAddStream(MediaStream stream){}
                public void onRemoveStream(MediaStream stream){dispatch(()->fail());}
                public void onDataChannel(DataChannel channel){dispatch(()->fail());}
                public void onRenegotiationNeeded(){}
                public void onTrack(RtpTransceiver transceiver){}
                public void onConnectionChange(PeerConnection.PeerConnectionState v){if(v==PeerConnection.PeerConnectionState.FAILED||v==PeerConnection.PeerConnectionState.DISCONNECTED||v==PeerConnection.PeerConnectionState.CLOSED)dispatch(()->fail());}
            });
            require(pc!=null);pc.setAudioPlayout(false);pc.setAudioRecording(false);
            DataChannel.Init init=new DataChannel.Init();init.ordered=true;init.negotiated=true;init.id=0;init.protocol="remote-ex-input-v1";
            dc=pc.createDataChannel("remote-ex-control",init);require(dc!=null);
            dc.registerObserver(new DataChannel.Observer(){
                public void onBufferedAmountChange(long n){}
                public void onStateChange(){dispatch(()->{if(dc.state()==DataChannel.State.CLOSED&&phase!=CLOSING)fail();});}
                public void onMessage(DataChannel.Buffer message){
                    if(!message.binary||message.data.remaining()==0||message.data.remaining()>1024||pendingMessages.incrementAndGet()>8){dispatch(()->fail());return;}
                    byte[] data=new byte[message.data.remaining()];message.data.get(data);
                    dispatch(()->{pendingMessages.decrementAndGet();received(data);});
                }
            });
            phase=WAIT_SIGNED;deadline=now()+25000;
            pc.setRemoteDescription(new Sdp(){
                @Override public void onSetSuccess(){dispatch(()->{
                    List<RtpTransceiver> transceivers=pc.getTransceivers();require(transceivers.size()==1&&transceivers.get(0).getMediaType()==MediaStreamTrack.MediaType.MEDIA_TYPE_VIDEO);
                    RtpTransceiver tr=transceivers.get(0);require(tr.setDirection(RtpTransceiver.RtpTransceiverDirection.RECV_ONLY));
                    require(tr.getReceiver().track() instanceof VideoTrack);video=(VideoTrack)tr.getReceiver().track();
                    pc.createAnswer(new Sdp(){
                        @Override public void onCreateSuccess(SessionDescription answer){dispatch(()->pc.setLocalDescription(new Sdp(){
                            @Override public void onSetSuccess(){dispatch(()->{
                                try{command(type("answer").put("sdp",answer.description));}catch(JSONException e){fail();}
                            });}
                        },answer));}
                    },new MediaConstraints());
                });}
            },new SessionDescription(SessionDescription.Type.OFFER,offer));
        }
        abstract class Sdp implements SdpObserver {
            public void onCreateSuccess(SessionDescription s){dispatch(()->fail());}
            public void onSetSuccess(){dispatch(()->fail());}
            public void onCreateFailure(String error){dispatch(()->fail("sdp_create","rejected"));}
            public void onSetFailure(String error){dispatch(()->fail("sdp_apply","rejected"));}
        }
        void sendIce(){
            if(phase!=WAIT_ICE||!gathered||iceSent)return;
            try{
                require(!candidates.isEmpty());
                JSONArray rows=new JSONArray();
                for(IceCandidate c:candidates)rows.put(new JSONObject().put("mline",c.sdpMLineIndex).put("candidate",c.sdp));
                command(type("ice").put("items",rows));iceSent=true;candidates.clear();
            }catch(Exception e){fail();}
        }
        void readStats(){
            statsPending=true;lastStats=now();
            pc.getStats(report->dispatch(()->{
                statsPending=false;
                try{
                    NativeRtcEvidence.Observed observed=NativeRtcEvidence.observe(report,localFp,remoteFp,force);
                    if(observed==null){if(phase==LIVE)fail();return;}
                    if(phase==WAIT_DTLS){command(type("connected").put("local",observed.local).put("remote",observed.remote).put("relay_both",observed.relayBoth));phase=WAIT_GEOMETRY;deadline=now()+50000;}
                }catch(Exception e){fail();}
            }));
        }
        void send(byte[] bytes){require(dc!=null&&dc.state()==DataChannel.State.OPEN&&bytes.length<=1024&&dc.bufferedAmount()+bytes.length<=65536&&dc.send(new DataChannel.Buffer(ByteBuffer.wrap(bytes),true)));}
        void received(byte[] bytes){
            if(Arrays.equals(bytes,ACK)){
                require(phase==STOPPING||phase==LIVE);clearInputLocal();renderAllowed=false;renderer.stop();phase=CLOSING;deadline=now()+8000;command(type("close"));return;
            }
            if(phase==WAIT_ACK&&Arrays.equals(bytes,READY_ACK)){
                require(!hostAck);hostAck=true;if(allow)activateVideo();return;
            }
            if(!allow&&bytes.length==3&&(bytes[0]&255)==0xd1&&bytes[2]==count&&(bytes[1]&255)<count+(count>1?1:0)){
                require(hostAck&&(phase==WAIT_ACK||phase==LIVE||phase==STOPPING));
                gotLayout=true;if(phase==WAIT_ACK)activateVideo();return;
            }
            throw new IllegalStateException("Unexpected media response");
        }
        void activateVideo(){
            require(video!=null&&hostAck&&(allow||gotLayout));send(HEARTBEAT);lastHeartbeat=now();
            phase=LIVE;liveAt=now();deadline=Long.MAX_VALUE;renderAllowed=true;
            sink=renderer.start(timestamp->{
                if(!active()||!renderAllowed||phase!=LIVE)return;
                frameAt=now();
                if(!rendered){
                    rendered=true;
                    status.setText(allow?R.string.native_controller_connected:R.string.native_controller_readonly);
                }
            },this::fail);
            video.addSink(sink);status.setText(R.string.native_controller_wait_video);
            next.setEnabled(!allow&&count>1);input.setEnabled(false);
        }
        void requestStop(){
            if(!active()||phase==CLOSING||phase==STOPPING)return;
            if(phase!=LIVE){end(R.string.native_controller_disconnected,true);return;}
            try{disableInput();if(!active())return;renderAllowed=false;renderer.stop();send(STOP);phase=STOPPING;deadline=now()+4000;stop.setEnabled(false);input.setEnabled(false);next.setEnabled(false);}
            catch(RuntimeException e){fail();}
        }
        void toggleInput(){
            if(enabled){disableInput();return;}
            if(!allow||phase!=LIVE||!rendered||frameAt==0||now()-frameAt>=1000||!hasWindowFocus())return;
            enabled=true;rate=0;rateStart=now();input.setText(R.string.native_controller_disable);keyboard.setEnabled(true);renderer.requestFocus();
        }
        void clearInputLocal(){enabled=false;drag=false;lastPoint=null;held.clear();keyDock.setVisibility(View.GONE);keyboard.setEnabled(false);input.setText(R.string.native_controller_enable);}
        void disableInput(){
            if(!enabled)return;clearInputLocal();
            try{if(dc!=null&&dc.state()==DataChannel.State.OPEN)send(encoder.release());}catch(RuntimeException e){if(!ended)fail();}
        }
        boolean emit(Supplier<byte[]> bytes){
            if(!enabled||!active()||phase!=LIVE||!rendered||frameAt==0||now()-frameAt>=1000||!hasWindowFocus()){disableInput();return false;}
            if(now()-rateStart>=1000){rateStart=now();rate=0;}
            if(++rate>160){disableInput();return false;}
            try{send(bytes.get());return true;}catch(RuntimeException e){fail();return false;}
        }
        int[] lastPoint;
        boolean touch(MotionEvent e){
            if(!enabled)return false;
            if(e.getPointerCount()!=1||e.getActionMasked()==MotionEvent.ACTION_CANCEL){disableInput();return true;}
            int[] p=NativeInput.point(e.getX(),e.getY(),renderer.getWidth(),renderer.getHeight(),gx,gy,gw,gh);
            if(p==null){if(drag)disableInput();return true;}
            lastPoint=p;
            switch(e.getActionMasked()){
                case MotionEvent.ACTION_DOWN: if(drag){disableInput();break;}drag=emit(()->encoder.move(p[0],p[1]))&&emit(()->encoder.button(1,true));lastMove=now();break;
                case MotionEvent.ACTION_MOVE: if(drag&&now()-lastMove>=25){lastMove=now();emit(()->encoder.move(p[0],p[1]));}break;
                case MotionEvent.ACTION_UP: if(drag){drag=false;if(emit(()->encoder.move(p[0],p[1])))emit(()->encoder.button(1,false));}break;
                default:disableInput();
            }return true;
        }
        void clickRight(){if(enabled&&!drag&&lastPoint!=null&&emit(()->encoder.move(lastPoint[0],lastPoint[1]))&&emit(()->encoder.button(3,true)))emit(()->encoder.button(3,false));}
        void scroll(int y){if(enabled&&!drag&&lastPoint!=null&&emit(()->encoder.move(lastPoint[0],lastPoint[1])))emit(()->encoder.scroll(0,y));}
        void tapKey(int key){if(enabled&&!drag&&held.isEmpty()&&emit(()->encoder.key(key,true)))emit(()->encoder.key(key,false));}
        void physicalKey(int key,int action){
            if(!enabled)return;
            if(action==KeyEvent.ACTION_DOWN&&!held.contains(key)){if(emit(()->encoder.key(key,true)))held.add(key);}
            else if(action==KeyEvent.ACTION_UP&&held.remove(key))emit(()->encoder.key(key,false));
        }
        void switchView(){if(!allow&&phase==LIVE&&count>1&&now()-lastSwitch>=500){lastSwitch=now();try{send(NEXT);}catch(RuntimeException e){fail();}}}
        void end(int message,boolean cancel){
            if(ended)return;ended=true;renderAllowed=false;renderer.stop();disableInput();
            if(cancel&&dc!=null&&phase==LIVE)try{send(STOP);}catch(RuntimeException ignored){}
            route.stop();
            if(video!=null&&sink!=null)try{video.removeSink(sink);}catch(RuntimeException ignored){}
            if(dc!=null){try{dc.unregisterObserver();dc.close();dc.dispose();}catch(RuntimeException ignored){}dc=null;}
            if(pc!=null){try{pc.close();pc.dispose();}catch(RuntimeException ignored){}pc=null;}
            if(factory!=null){try{factory.dispose();}catch(RuntimeException ignored){}factory=null;}
            if(current==this){current=null;showSetup(message);}
        }
    }
}
