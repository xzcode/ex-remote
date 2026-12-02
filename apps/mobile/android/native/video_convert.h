// Fixed compat-canvas I420 -> Android ARGB. No GL, allocation or OS capture.
#ifndef REX_VIDEO_CONVERT_H
#define REX_VIDEO_CONVERT_H
#include <stdint.h>
#include <stddef.h>

enum { REX_W=960, REX_H=540, REX_PIXELS=REX_W*REX_H };
static int rex_plane_ok(const uint8_t *p,size_t size,int stride,int width,int height){
    return p && stride>=width && stride<=4096 &&
        size >= (size_t)(height-1)*(size_t)stride+(size_t)width;
}
static uint32_t rex_clip(int v){
    if(v<=0)return 0;
    if(v>=255*256)return 255;
    return (uint32_t)(v/256);
}
static int rex_i420_to_argb(const uint8_t *y,size_t yn,int ys,
        const uint8_t *u,size_t un,int us,const uint8_t *v,size_t vn,int vs,
        int32_t *out,size_t count){
    if(!out || count!=REX_PIXELS ||
       !rex_plane_ok(y,yn,ys,REX_W,REX_H) ||
       !rex_plane_ok(u,un,us,REX_W/2,REX_H/2) ||
       !rex_plane_ok(v,vn,vs,REX_W/2,REX_H/2))return 0;
    for(int row=0;row<REX_H;row++){
        const uint8_t *yr=y+(size_t)row*ys;
        const uint8_t *ur=u+(size_t)(row/2)*us,*vr=v+(size_t)(row/2)*vs;
        int32_t *dst=out+(size_t)row*REX_W;
        for(int x=0;x<REX_W;x++){
            int c=(int)yr[x]-16,d=(int)ur[x/2]-128,e=(int)vr[x/2]-128;
            if(c<0)c=0;
            int lum=298*c+128;
            uint32_t r=rex_clip(lum+409*e),g=rex_clip(lum-100*d-208*e),b=rex_clip(lum+516*d);
            dst[x]=(int32_t)(0xff000000u|(r<<16)|(g<<8)|b);
        }
    }
    return 1;
}
#endif
