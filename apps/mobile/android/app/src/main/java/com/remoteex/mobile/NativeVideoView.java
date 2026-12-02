package com.remoteex.mobile;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.RectF;
import android.os.Looper;
import android.view.View;
import java.nio.ByteBuffer;
import java.util.Arrays;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.function.LongConsumer;
import org.webrtc.VideoFrame;
import org.webrtc.VideoSink;

// Old-device renderer: bounded software I420 conversion and a single
// pending frame. No application-owned EGL context, GPU fence or readback.
// All Bitmap updates and View drawing happen on the main thread.
final class NativeVideoView extends View {
    static final int WIDTH=960,HEIGHT=540;
    private static native boolean nativeConvert(ByteBuffer y,int ys,ByteBuffer u,int us,ByteBuffer v,int vs,int[] output);
    private final Paint paint=new Paint(Paint.FILTER_BITMAP_FLAG);
    private final RectF fitted=new RectF();
    private Bitmap bitmap;
    private FrameSink current;
    private boolean pendingDraw;
    private long timestamp;

    NativeVideoView(Context context){
        super(context);setLayerType(View.LAYER_TYPE_SOFTWARE,null);
        setBackgroundColor(Color.BLACK);
    }
    VideoSink start(LongConsumer drawn,Runnable failed){
        ui();stop();
        bitmap=Bitmap.createBitmap(WIDTH,HEIGHT,Bitmap.Config.ARGB_8888);
        bitmap.eraseColor(Color.BLACK);
        current=new FrameSink(drawn,failed);invalidate();
        return current;
    }
    void stop(){
        ui();
        FrameSink old=current;current=null;pendingDraw=false;
        if(old!=null)old.open=false;
        if(bitmap!=null){bitmap.eraseColor(Color.BLACK);bitmap=null;}
        invalidate();
    }
    private static void ui(){
        if(Looper.myLooper()!=Looper.getMainLooper())throw new IllegalStateException("Video view requires UI thread");
    }
    @Override protected void onDraw(Canvas canvas){
        super.onDraw(canvas);canvas.drawColor(Color.BLACK);
        FrameSink s=current;
        if(s==null||!s.open||bitmap==null||getWidth()<=0||getHeight()<=0)return;
        float scale=Math.min(getWidth()/(float)WIDTH,getHeight()/(float)HEIGHT);
        float w=WIDTH*scale,h=HEIGHT*scale;
        fitted.set((getWidth()-w)/2,(getHeight()-h)/2,(getWidth()+w)/2,(getHeight()+h)/2);
        canvas.drawBitmap(bitmap,null,fitted,paint);
        if(pendingDraw){
            pendingDraw=false;
            s.pending.set(false);
            if(s.open&&current==s)s.drawn.accept(timestamp);
        }
    }
    private final class FrameSink implements VideoSink {
        final LongConsumer drawn;final Runnable failed;
        final int[] pixels=new int[WIDTH*HEIGHT];
        final AtomicBoolean pending=new AtomicBoolean();
        final AtomicBoolean reported=new AtomicBoolean();
        volatile boolean open=true;
        FrameSink(LongConsumer drawn,Runnable failed){this.drawn=drawn;this.failed=failed;}
        private void failure(){
            open=false;
            if(reported.compareAndSet(false,true))post(()->{
                if(current==this){stop();failed.run();}
            });
        }
        @Override public void onFrame(VideoFrame frame){
            if(!open)return;
            if(frame.getRotation()!=0||frame.getRotatedWidth()!=WIDTH||frame.getRotatedHeight()!=HEIGHT){
                failure();return;
            }
            // Drop rather than queue remote frames if UI drawing is slower
            // than decode. A new frame never overwrites a pending bitmap.
            if(!pending.compareAndSet(false,true))return;
            VideoFrame.I420Buffer i420=null;
            boolean posted=false;
            try{
                if(!open)return;
                i420=frame.getBuffer().toI420();
                if(i420==null||i420.getWidth()!=WIDTH||i420.getHeight()!=HEIGHT||
                    !nativeConvert(i420.getDataY().slice(),i420.getStrideY(),i420.getDataU().slice(),i420.getStrideU(),i420.getDataV().slice(),i420.getStrideV(),pixels)){
                    failure();return;
                }
                long ts=frame.getTimestampNs();
                posted=post(()->{
                    try{
                        if(!open||current!=this||bitmap==null)return;
                        bitmap.setPixels(pixels,0,WIDTH,0,0,WIDTH,HEIGHT);
                        timestamp=ts;pendingDraw=true;invalidate();
                    }catch(RuntimeException error){failure();}
                    finally{
                        Arrays.fill(pixels,0);
                        if(!open||current!=this||!pendingDraw)pending.set(false);
                    }
                });
                if(!posted)failure();
            }catch(RuntimeException|LinkageError error){failure();}
            finally{
                if(i420!=null)i420.release();
                if(!posted){Arrays.fill(pixels,0);pending.set(false);}
            }
        }
    }
}
