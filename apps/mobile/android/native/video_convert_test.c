#include "video_convert.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int main(void){
    const int ys=REX_W+16,cs=REX_W/2+8;
    size_t yn=(size_t)ys*REX_H,cn=(size_t)cs*REX_H/2;
    uint8_t *y=malloc(yn),*u=malloc(cn),*v=malloc(cn);
    int32_t *out=malloc((size_t)REX_PIXELS*sizeof(*out));
    assert(y&&u&&v&&out);
    memset(y,16,yn);memset(u,128,cn);memset(v,128,cn);
    assert(rex_i420_to_argb(y,yn,ys,u,cn,cs,v,cn,cs,out,REX_PIXELS));
    for(size_t i=0;i<REX_PIXELS;i++)assert((uint32_t)out[i]==0xff000000u);
    memset(y,235,yn);
    assert(rex_i420_to_argb(y,yn,ys,u,cn,cs,v,cn,cs,out,REX_PIXELS));
    for(size_t i=0;i<REX_PIXELS;i++)assert((uint32_t)out[i]==0xffffffffu);
    memset(y,81,yn);memset(u,90,cn);memset(v,240,cn);
    assert(rex_i420_to_argb(y,yn,ys,u,cn,cs,v,cn,cs,out,REX_PIXELS));
    assert(((uint32_t)out[REX_PIXELS-1]&0x00ff0000u)>=0x00fa0000u);
    int32_t before=out[0];
    assert(!rex_i420_to_argb(y,yn,ys,u,cn,cs,v,cn,cs,out,REX_PIXELS-1));
    assert(!rex_i420_to_argb(y,1,ys,u,cn,cs,v,cn,cs,out,REX_PIXELS));
    assert(!rex_i420_to_argb(y,yn,1,u,cn,cs,v,cn,cs,out,REX_PIXELS));
    assert(!rex_i420_to_argb(y,yn,ys,u,cn,-1,v,cn,cs,out,REX_PIXELS));
    assert(out[0]==before);
    free(y);free(u);free(v);free(out);
    puts("PASS actual native I420 conversion, padded strides, color and bounds");
}
