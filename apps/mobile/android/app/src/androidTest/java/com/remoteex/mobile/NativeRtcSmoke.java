package com.remoteex.mobile;

import android.app.Activity;
import android.app.Instrumentation;
import android.os.SystemClock;
import android.widget.FrameLayout;
import java.nio.ByteBuffer;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.*;
import org.webrtc.*;

// Two real native PeerConnections, synthetic video, isolated on-device ICE
// with no configured external servers. This is not a physical host/OS input
// test. The native Rust WSS/signature integration is tested independently.
final class NativeRtcSmoke {
    private static void require(boolean v,String reason){if(!v)throw new AssertionError(reason);}
    private static <T> T get(CompletableFuture<T> f) throws Exception{return f.get(12,TimeUnit.SECONDS);}
    private static class Sdp implements SdpObserver {
        final CompletableFuture<SessionDescription> created=new CompletableFuture<>();
        final CompletableFuture<Boolean> set=new CompletableFuture<>();
        public void onCreateSuccess(SessionDescription s){created.complete(s);}
        public void onSetSuccess(){set.complete(true);}
        public void onCreateFailure(String e){created.completeExceptionally(new IllegalStateException("SDP creation failed"));}
        public void onSetFailure(String e){set.completeExceptionally(new IllegalStateException("SDP apply failed"));}
    }
    private static void apply(PeerConnection p,SessionDescription s,boolean local)throws Exception{
        Sdp o=new Sdp();if(local)p.setLocalDescription(o,s);else p.setRemoteDescription(o,s);get(o.set);
    }
    private static class Observer implements PeerConnection.Observer {
        final List<IceCandidate> items=Collections.synchronizedList(new ArrayList<>());
        final CountDownLatch gathering=new CountDownLatch(1);
        final AtomicBoolean failed=new AtomicBoolean();
        public void onSignalingChange(PeerConnection.SignalingState s){}
        public void onIceConnectionChange(PeerConnection.IceConnectionState s){if(s==PeerConnection.IceConnectionState.FAILED)failed.set(true);}
        public void onIceConnectionReceivingChange(boolean s){}
        public void onIceGatheringChange(PeerConnection.IceGatheringState s){if(s==PeerConnection.IceGatheringState.COMPLETE)gathering.countDown();}
        public void onIceCandidate(IceCandidate c){if(items.size()<128)items.add(c);else failed.set(true);}
        public void onIceCandidatesRemoved(IceCandidate[] s){}
        public void onAddStream(MediaStream s){}
        public void onRemoveStream(MediaStream s){}
        public void onDataChannel(DataChannel s){failed.set(true);}
        public void onRenegotiationNeeded(){}
    }
    private static String fingerprint(String sdp){
        String expected=null;int count=0;
        for(String line:sdp.split("\\r?\\n"))if(line.startsWith("a=fingerprint:")){
            require(line.matches("(?i)a=fingerprint:sha-256 ([0-9a-f]{2}:){31}[0-9a-f]{2}"),"Missing SHA-256 SDP fingerprint");
            String fp=line.substring("a=fingerprint:sha-256 ".length()).replace(":","").toLowerCase(Locale.ROOT);
            require(expected==null||expected.equals(fp),"Mixed fixture fingerprints");expected=fp;count++;
        }
        require(expected!=null&&count<=8,"Missing fixture fingerprint");return expected;
    }
    private static void fill(ByteBuffer b,int value){while(b.hasRemaining())b.put((byte)value);b.rewind();}
    private static void frame(VideoSource src,int y){
        JavaI420Buffer buf=JavaI420Buffer.allocate(960,540);
        fill(buf.getDataY(),y);fill(buf.getDataU(),128);fill(buf.getDataV(),128);
        VideoFrame f=new VideoFrame(buf,0,System.nanoTime());
        try{src.getCapturerObserver().onFrameCaptured(f);}finally{f.release();}
    }
    private static String videoCounters(RTCStatsReport report,String type){
        StringBuilder out=new StringBuilder();
        for(RTCStats stats:report.getStatsMap().values()){
            Map<String,Object> row=stats.getMembers();
            if(!type.equals(stats.getType())||!"video".equals(row.get("kind"))&&!"video".equals(row.get("mediaType")))continue;
            for(String name:new String[]{"framesEncoded","framesDecoded","framesReceived","frameWidth","frameHeight","packetsSent","packetsReceived","bytesSent","bytesReceived"}){
                Object value=row.get(name);
                if(value instanceof Number)out.append(name).append(':').append(((Number)value).longValue()).append(',');
            }
            break;
        }
        return out.length()==0?"none":out.toString();
    }
    private static byte[] hex(String text){
        byte[] b=new byte[text.length()/2];for(int i=0;i<b.length;i++)b[i]=(byte)Integer.parseInt(text.substring(i*2,i*2+2),16);return b;
    }
    static void run(Activity activity,Instrumentation instrumentation)throws Exception{
        PeerConnectionFactory.initialize(PeerConnectionFactory.InitializationOptions.builder(activity).createInitializationOptions());
        PeerConnectionFactory.Options opts=new PeerConnectionFactory.Options();opts.disableNetworkMonitor=true;
        PeerConnectionFactory factory=PeerConnectionFactory.builder().setOptions(opts)
            .setVideoEncoderFactory(new SoftwareVideoEncoderFactory()).setVideoDecoderFactory(new SoftwareVideoDecoderFactory()).createPeerConnectionFactory();
        PeerConnection a=null,b=null;VideoSource source=null;VideoTrack tx=null,rx=null;DataChannel da=null,db=null;
        final AtomicReference<NativeVideoView> surface=new AtomicReference<>();
        final AtomicReference<VideoSink> renderer=new AtomicReference<>();
        final AtomicBoolean dark=new AtomicBoolean(),light=new AtomicBoolean(),renderError=new AtomicBoolean();
        final AtomicInteger received=new AtomicInteger(),drawn=new AtomicInteger(),wrongSize=new AtomicInteger();
        final AtomicReference<String> dimensions=new AtomicReference<>("none");
        final Map<Long,Integer> levels=new ConcurrentHashMap<>();
        VideoSink sink=null;
        try{
            instrumentation.runOnMainSync(()->{
                NativeVideoView v=new NativeVideoView(activity);surface.set(v);
                FrameLayout panel=new FrameLayout(activity);panel.addView(v,new FrameLayout.LayoutParams(-1,-1));activity.setContentView(panel);
                renderer.set(v.start(timestamp->{
                    drawn.incrementAndGet();
                    Integer level=levels.remove(timestamp);
                    if(level!=null){if(level<80)dark.set(true);if(level>160)light.set(true);}
                },()->renderError.set(true)));
            });
            PeerConnection.RTCConfiguration config=new PeerConnection.RTCConfiguration(Collections.emptyList());
            config.sdpSemantics=PeerConnection.SdpSemantics.UNIFIED_PLAN;config.bundlePolicy=PeerConnection.BundlePolicy.MAXBUNDLE;
            Observer oa=new Observer(),ob=new Observer();
            a=factory.createPeerConnection(config,oa);b=factory.createPeerConnection(config,ob);
            require(a!=null&&b!=null,"Native PeerConnection creation failed");
            a.setAudioRecording(false);a.setAudioPlayout(false);b.setAudioRecording(false);b.setAudioPlayout(false);
            // Match the real desktop's fixed 960x540/10fps screen profile.
            // Camera adaptation may downscale the fixture even though the
            // desktop host sends an exact fixed canvas.
            source=factory.createVideoSource(true);
            source.adaptOutputFormat(960,540,10);
            tx=factory.createVideoTrack("fixture-video",source);
            RtpTransceiver transceiver=a.addTransceiver(tx,new RtpTransceiver.RtpTransceiverInit(RtpTransceiver.RtpTransceiverDirection.SEND_ONLY));
            List<RtpCapabilities.CodecCapability> vp8=new ArrayList<>();
            for(RtpCapabilities.CodecCapability codec:factory.getRtpSenderCapabilities(MediaStreamTrack.MediaType.MEDIA_TYPE_VIDEO).codecs)
                if("VP8".equalsIgnoreCase(codec.name))vp8.add(codec);
            require(!vp8.isEmpty()&&transceiver.setCodecPreferences(vp8).isSuccess(),"VP8 unavailable");
            DataChannel.Init init=new DataChannel.Init();init.id=0;init.negotiated=true;init.ordered=true;init.protocol="remote-ex-input-v1";
            da=a.createDataChannel("remote-ex-control",init);db=b.createDataChannel("remote-ex-control",init);
            require(da!=null&&db!=null,"Native data channel unavailable");
            ArrayBlockingQueue<byte[]> messages=new ArrayBlockingQueue<>(8);
            da.registerObserver(new DataChannel.Observer(){
                public void onBufferedAmountChange(long n){}
                public void onStateChange(){}
                public void onMessage(DataChannel.Buffer buffer){if(!buffer.binary||buffer.data.remaining()>1024){oa.failed.set(true);return;}byte[] bytes=new byte[buffer.data.remaining()];buffer.data.get(bytes);if(!messages.offer(bytes))oa.failed.set(true);}
            });
            Sdp createOffer=new Sdp();a.createOffer(createOffer,new MediaConstraints());SessionDescription offer=get(createOffer.created);
            require(offer.description.contains("VP8/90000"),"Native VP8 offer unavailable");
            apply(a,offer,true);apply(b,offer,false);
            List<RtpTransceiver> tr=b.getTransceivers();require(tr.size()==1&&tr.get(0).getReceiver().track() instanceof VideoTrack,"Unexpected native receiver");
            require(tr.get(0).setDirection(RtpTransceiver.RtpTransceiverDirection.RECV_ONLY),"Receive-only direction refused");
            rx=(VideoTrack)tr.get(0).getReceiver().track();
            Sdp createAnswer=new Sdp();b.createAnswer(createAnswer,new MediaConstraints());SessionDescription answer=get(createAnswer.created);
            require(answer.description.contains("a=recvonly")&&!answer.description.contains("a=sendrecv"),"Invalid receiver answer");
            apply(b,answer,true);apply(a,answer,false);
            RtpSender sender=transceiver.getSender();
            RtpParameters parameters=sender.getParameters();
            require(parameters.encodings.size()==1,"Unexpected fixture sender encoding");
            parameters.degradationPreference=RtpParameters.DegradationPreference.MAINTAIN_RESOLUTION;
            RtpParameters.Encoding encoding=parameters.encodings.get(0);
            encoding.scaleResolutionDownBy=1.0;encoding.maxFramerate=10;encoding.maxBitrateBps=1500000;
            require(sender.setParameters(parameters),"Compat sender resolution configuration refused");
            require(a.setBitrate(500000,1500000,2000000),"Compat sender bitrate configuration refused");
            require(oa.gathering.await(18,TimeUnit.SECONDS)&&ob.gathering.await(18,TimeUnit.SECONDS),"Native ICE gather timeout");
            require(!oa.items.isEmpty()&&!ob.items.isEmpty(),"Native local ICE empty");
            synchronized(oa.items){for(IceCandidate c:oa.items)require(b.addIceCandidate(c),"Receiver rejected local fixture candidate");}
            synchronized(ob.items){for(IceCandidate c:ob.items)require(a.addIceCandidate(c),"Sender rejected local fixture candidate");}
            long deadline=SystemClock.elapsedRealtime()+20000;boolean connected=false;
            String af=fingerprint(offer.description),bf=fingerprint(answer.description);require(!af.equals(bf),"DTLS identity collision");
            while(SystemClock.elapsedRealtime()<deadline){
                require(!oa.failed.get()&&!ob.failed.get(),"Native local transport failed");
                if(a.connectionState()==PeerConnection.PeerConnectionState.CONNECTED&&b.connectionState()==PeerConnection.PeerConnectionState.CONNECTED
                    &&da.state()==DataChannel.State.OPEN&&db.state()==DataChannel.State.OPEN){
                    CompletableFuture<RTCStatsReport> stats=new CompletableFuture<>();b.getStats(stats::complete);
                    RTCStatsReport report=get(stats);
                    if(NativeRtcEvidence.observe(report,bf,af,false)!=null){
                        boolean refused=false;try{NativeRtcEvidence.observe(report,bf,"0"+af.substring(1),false);}catch(IllegalStateException expected){refused=true;}
                        // Guarantee a changed hash even when the first digit was 0.
                        if(af.startsWith("0")){refused=false;try{NativeRtcEvidence.observe(report,bf,"1"+af.substring(1),false);}catch(IllegalStateException expected){refused=true;}}
                        require(refused,"Wrong observed DTLS pin accepted");connected=true;break;
                    }
                }SystemClock.sleep(200);
            }
            require(connected,"Actual native DTLS certificate evidence unavailable");
            android.util.Log.i("RemoteEXOfflineSmoke","stage=native_dtls_verified");
            sink=f->{
                received.incrementAndGet();
                dimensions.set(f.getRotatedWidth()+"x"+f.getRotatedHeight());
                if(f.getRotatedWidth()!=960||f.getRotatedHeight()!=540||f.getRotation()!=0){wrongSize.incrementAndGet();return;}
                VideoFrame.I420Buffer i=f.getBuffer().toI420();
                if(i==null)return;
                try{
                    // Correlate the actual decoded luma with the timestamp
                    // acknowledged by the real Android Canvas draw callback.
                    // Do not log pixels, frames, SDP, keys or addresses.
                    if(levels.size()<256)levels.put(f.getTimestampNs(),i.getDataY().get(0)&255);
                }finally{i.release();}
                VideoSink v=renderer.get();if(v!=null)v.onFrame(f);
            };
            rx.addSink(sink);source.getCapturerObserver().onCapturerStarted(true);
            deadline=SystemClock.elapsedRealtime()+20000;
            int sent=0;
            while(SystemClock.elapsedRealtime()<deadline&&!(dark.get()&&light.get()&&drawn.get()>=2)&&!renderError.get()){
                // Alternate both synthetic levels, including after bandwidth
                // warm-up, instead of showing the dark level only at startup.
                frame(source,(sent++/20)%2==0?48:200);SystemClock.sleep(100);
            }
            CompletableFuture<RTCStatsReport> outgoing=new CompletableFuture<>(),incoming=new CompletableFuture<>();
            a.getStats(outgoing::complete);b.getStats(incoming::complete);
            String stats=" tx="+videoCounters(get(outgoing),"outbound-rtp")+" rx="+videoCounters(get(incoming),"inbound-rtp");
            String evidence="submitted="+sent+" received="+received.get()+" wrong_size="+wrongSize.get()+" last_size="+dimensions.get()+" drawn="+drawn.get()+" dark="+dark.get()+" light="+light.get()+" render_error="+renderError.get()+stats;
            android.util.Log.i("RemoteEXOfflineSmoke","native_media "+evidence);
            require(dark.get()&&light.get()&&drawn.get()>=2&&!renderError.get(),"Actual native VP8 decode/render missing: "+evidence);
            String sid=String.join("",Collections.nCopies(16,"07"));
            NativeInput input=new NativeInput(sid);
            byte[] move=input.move(1,2),key=input.key(4,true),release=input.release();
            require(Arrays.equals(move,hex("08011210"+sid+"1801520408011002")),"Native protobuf vector differs");
            for(byte[] packet:new byte[][]{move,key,release}){
                require(db.send(new DataChannel.Buffer(ByteBuffer.wrap(packet),true)),"Native data send refused");
                require(Arrays.equals(messages.poll(5,TimeUnit.SECONDS),packet),"Native data channel packet differs");
            }
            require(NativeInput.point(480,270,960,540,0,0,960,540)!=null&&NativeInput.point(10,270,960,540,100,0,760,540)==null,"Native viewport bounds failed");
            require(!oa.failed.get()&&!ob.failed.get(),"Native media fixture failed");
        }finally{
            if(rx!=null&&sink!=null)rx.removeSink(sink);
            if(source!=null)source.getCapturerObserver().onCapturerStopped();
            if(da!=null){da.unregisterObserver();da.close();da.dispose();}
            if(db!=null){db.close();db.dispose();}
            if(a!=null){a.close();a.dispose();}if(b!=null){b.close();b.dispose();}
            if(tx!=null)tx.dispose();if(source!=null)source.dispose();factory.dispose();
            instrumentation.runOnMainSync(()->{NativeVideoView v=surface.getAndSet(null);if(v!=null)v.stop();renderer.set(null);});
        }
    }
    private NativeRtcSmoke(){}
}
