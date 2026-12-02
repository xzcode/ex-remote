package com.remoteex.mobile;

import java.io.ByteArrayOutputStream;
import android.view.KeyEvent;

final class NativeInput {
    private final byte[] session=new byte[16];
    private long sequence;
    NativeInput(String sid){
        if(sid==null||!sid.matches("[0-9a-f]{32}")||sid.matches("0+"))throw new IllegalArgumentException("Invalid session");
        for(int i=0;i<16;i++)session[i]=(byte)Integer.parseInt(sid.substring(i*2,i*2+2),16);
    }
    private static void varint(ByteArrayOutputStream out,long v){
        if(v<0)throw new IllegalArgumentException("Negative varint");
        while(v>=128){out.write((int)(v&127)|128);v>>>=7;}out.write((int)v);
    }
    private static void field(ByteArrayOutputStream out,int n,long v){varint(out,n*8);varint(out,v);}
    private static void bytes(ByteArrayOutputStream out,int n,byte[] value){varint(out,n*8+2);varint(out,value.length);out.write(value,0,value.length);}
    private byte[] event(int tag,byte[] body){
        if(sequence==Long.MAX_VALUE)throw new IllegalStateException("Input sequence exhausted");
        ByteArrayOutputStream out=new ByteArrayOutputStream(48);
        field(out,1,1);bytes(out,2,session);field(out,3,++sequence);bytes(out,tag,body);return out.toByteArray();
    }
    byte[] move(int x,int y){
        if(x<0||x>65535||y<0||y>65535)throw new IllegalArgumentException("Pointer outside bounds");
        ByteArrayOutputStream b=new ByteArrayOutputStream(8);field(b,1,x);field(b,2,y);return event(10,b.toByteArray());
    }
    byte[] button(int button,boolean down){
        if(button<1||button>3)throw new IllegalArgumentException("Unknown button");
        ByteArrayOutputStream b=new ByteArrayOutputStream(4);field(b,1,button);field(b,2,down?1:0);return event(11,b.toByteArray());
    }
    byte[] key(int usage,boolean down){
        if(!validUsage(usage))throw new IllegalArgumentException("Unknown physical key");
        ByteArrayOutputStream b=new ByteArrayOutputStream(6);field(b,1,usage);field(b,2,down?1:0);return event(12,b.toByteArray());
    }
    byte[] scroll(int x,int y){
        if(x< -1200||x>1200||y< -1200||y>1200)throw new IllegalArgumentException("Scroll outside bounds");
        ByteArrayOutputStream b=new ByteArrayOutputStream(8);field(b,1,x<0?-2L*x-1:2L*x);field(b,2,y<0?-2L*y-1:2L*y);return event(13,b.toByteArray());
    }
    byte[] release(){return event(14,new byte[0]);}
    static boolean validUsage(int k){return (k>=4&&k<=57)||(k>=58&&k<=69)||(k>=73&&k<=82)||(k>=224&&k<=231);}
    static int usage(int k){
        if(k>=KeyEvent.KEYCODE_A&&k<=KeyEvent.KEYCODE_Z)return 4+k-KeyEvent.KEYCODE_A;
        if(k>=KeyEvent.KEYCODE_1&&k<=KeyEvent.KEYCODE_9)return 30+k-KeyEvent.KEYCODE_1;
        if(k==KeyEvent.KEYCODE_0)return 39;
        if(k>=KeyEvent.KEYCODE_F1&&k<=KeyEvent.KEYCODE_F12)return 58+k-KeyEvent.KEYCODE_F1;
        switch(k){
            case KeyEvent.KEYCODE_ENTER:return 40;case KeyEvent.KEYCODE_ESCAPE:return 41;
            case KeyEvent.KEYCODE_DEL:return 42;case KeyEvent.KEYCODE_TAB:return 43;case KeyEvent.KEYCODE_SPACE:return 44;
            case KeyEvent.KEYCODE_MINUS:return 45;case KeyEvent.KEYCODE_EQUALS:return 46;
            case KeyEvent.KEYCODE_LEFT_BRACKET:return 47;case KeyEvent.KEYCODE_RIGHT_BRACKET:return 48;case KeyEvent.KEYCODE_BACKSLASH:return 49;
            case KeyEvent.KEYCODE_SEMICOLON:return 51;case KeyEvent.KEYCODE_APOSTROPHE:return 52;case KeyEvent.KEYCODE_GRAVE:return 53;
            case KeyEvent.KEYCODE_COMMA:return 54;case KeyEvent.KEYCODE_PERIOD:return 55;case KeyEvent.KEYCODE_SLASH:return 56;case KeyEvent.KEYCODE_CAPS_LOCK:return 57;
            case KeyEvent.KEYCODE_INSERT:return 73;case KeyEvent.KEYCODE_MOVE_HOME:return 74;case KeyEvent.KEYCODE_PAGE_UP:return 75;
            case KeyEvent.KEYCODE_FORWARD_DEL:return 76;case KeyEvent.KEYCODE_MOVE_END:return 77;case KeyEvent.KEYCODE_PAGE_DOWN:return 78;
            case KeyEvent.KEYCODE_DPAD_RIGHT:return 79;case KeyEvent.KEYCODE_DPAD_LEFT:return 80;case KeyEvent.KEYCODE_DPAD_DOWN:return 81;case KeyEvent.KEYCODE_DPAD_UP:return 82;
            case KeyEvent.KEYCODE_CTRL_LEFT:return 224;case KeyEvent.KEYCODE_SHIFT_LEFT:return 225;case KeyEvent.KEYCODE_ALT_LEFT:return 226;case KeyEvent.KEYCODE_META_LEFT:return 227;
            case KeyEvent.KEYCODE_CTRL_RIGHT:return 228;case KeyEvent.KEYCODE_SHIFT_RIGHT:return 229;case KeyEvent.KEYCODE_ALT_RIGHT:return 230;case KeyEvent.KEYCODE_META_RIGHT:return 231;
            default:return 0;
        }
    }
    // Map the fitted full 960x540 canvas through the authenticated host
    // capture rectangle. Never clamp a touch outside the approved display.
    static int[] point(float x,float y,int viewW,int viewH,int gx,int gy,int gw,int gh){
        if(!Float.isFinite(x)||!Float.isFinite(y)||viewW<=0||viewH<=0||gw<2||gh<2||gx<0||gy<0||gx+gw>960||gy+gh>540)return null;
        double scale=Math.min(viewW/960.0,viewH/540.0);
        double px=(x-(viewW-960*scale)/2)/scale-gx,py=(y-(viewH-540*scale)/2)/scale-gy;
        if(px<0||py<0||px>=gw||py>=gh)return null;
        return new int[]{(int)Math.min(65535,Math.round(px*65535/(gw-1))),(int)Math.min(65535,Math.round(py*65535/(gh-1)))};
    }
}
