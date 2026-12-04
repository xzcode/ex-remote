// Layout-only fixture using the actual controller markup, CSS, localization
// and generated keyboard controls. No identity, authorization, media, WSS
// or remote input is simulated or claimed.
import assert from "node:assert/strict";
import {chromium} from "playwright";
import {serve} from "./serve.mjs";
const {server,url}=await serve(0,null,"wss://127.0.0.1:9443/v1/ws",{stun:null,turn:[],relayOnly:false,control:true,extended:true});
let browser;
try{
    browser=await chromium.launch({headless:true,args:["--disable-background-networking"]});
    for(const language of ["en","zh","de","fr","es","pt","ja","ko"]){
        const context=await browser.newContext({permissions:[],isMobile:true,hasTouch:true,locale:"en-US",viewport:{width:390,height:844}});
        const outside=[],sockets=[],errors=[];
        await context.route("**/*",route=>{
            if(new URL(route.request().url()).origin!==url){outside.push("external HTTP");return route.abort();}
            return route.continue();
        });
        await context.addInitScript(lang=>localStorage.setItem("remote-ex.controller.language.v1",lang),language);
        const page=await context.newPage();
        page.on("pageerror",e=>errors.push(e.name));
        page.on("websocket",()=>sockets.push("unexpected"));
        await page.goto(url+"/view.html");
        await page.locator(".viewer-brand img").evaluate(img=>img.decode());
        assert(await page.locator(".viewer-brand img").evaluate(img=>img.naturalWidth>0));
        await page.waitForFunction(()=>!document.querySelector("#view-recheck").disabled&&["idle","error"].includes(document.querySelector("#view-status").dataset.state),null,{timeout:45000});
        assert(await page.locator("#session-summary").isHidden());
        assert(await page.locator("#view-connect").isDisabled());
        // Exercise CSS states only, never call ViewSession or change the
        // session status/authorization. Empty video is a local layout surface.
        await page.evaluate(()=>{
            const $=id=>document.getElementById(id);
            document.body.classList.add("session-live","tools-open");
            for(const id of ["session-summary","view-tools-toggle","view-video","inspect-toggle","input-mode-wrap","input-enable","input-disable","input-status","quality-wrap","quality-status"])$(id).hidden=false;
            $("view-placeholder").hidden=true;
            $("view-next").disabled=false;
        });
        const measure=()=>page.evaluate(()=>{
            const r=id=>{const x=document.getElementById(id).getBoundingClientRect();return {x:x.x,y:x.y,w:x.width,h:x.height,right:x.right,bottom:x.bottom};};
            const frame=r("inspection-frame"),tools=r("view-tools"),stop=r("view-disconnect"),toggle=r("view-tools-toggle"),summary=r("session-summary");
            return {frame,tools,stop,toggle,summary,viewport:{w:innerWidth,h:innerHeight},scrollWidth:document.documentElement.scrollWidth,bodyHeight:document.body.getBoundingClientRect().height};
        });
        const inside=(r,w,h)=>r.x>=-1&&r.y>=-1&&r.w>0&&r.h>0&&r.right<=w+1&&r.bottom<=h+1;
        for(const [width,height] of [[320,568],[390,844],[640,320],[844,390]]){
            await page.setViewportSize({width,height});
            const g=await measure(),label=language+" "+width+"x"+height;
            assert(g.scrollWidth<=width+1,label+" horizontal overflow");
            assert(Math.abs(g.bodyHeight-height)<=2,label+" body height");
            assert(inside(g.stop,width,height)&&inside(g.toggle,width,height)&&inside(g.summary,width,height),label+" header action unreachable");
            assert(inside(g.frame,width,height)&&inside(g.tools,width,height),label+" surface outside viewport");
            assert(g.frame.w>=width*.42&&g.frame.h>=height*.25,label+" picture too small "+JSON.stringify(g));
            assert(g.stop.h>=44&&g.toggle.h>=44,label+" touch targets too small");
            // Mode text and elapsed-time updates may not move the input
            // surface, including the longer translations on small displays.
            for(const [mode,key] of [["disabled","Input disabled"],["input","Input active"],["zoom","Local zoom"]]){
                await page.evaluate(async({language,mode,key})=>{
                    const {localeText}=await import("/controller-ui.js");
                    const state=document.querySelector("#session-input-state");
                    state.dataset.mode=mode;state.textContent=localeText(language,key);
                    document.querySelector("#session-route").textContent="P2P";
                    document.querySelector("#session-remaining").textContent=mode==="input"?"10:00:00":"00:04:59";
                },{language,mode,key});
                const updated=await measure();
                assert(inside(updated.summary,width,height)&&inside(updated.stop,width,height),label+" mode summary clipped");
                assert(Math.abs(updated.frame.y-g.frame.y)<=1&&Math.abs(updated.frame.h-g.frame.h)<=1,label+" summary moved picture");
            }
            if(width>=640)assert(g.frame.right<=g.tools.x+1,label+" landscape tools overlay video");
            else assert(g.frame.bottom<=g.tools.y+1,label+" portrait tools overlay video");
            await page.evaluate(()=>{document.body.classList.remove("tools-open");document.querySelector("#view-tools").hidden=true;});
            const collapsed=await measure();
            assert(collapsed.frame.w*collapsed.frame.h>=g.frame.w*g.frame.h-2,label+" collapse reduced viewing area");
            assert(inside(collapsed.stop,width,height)&&inside(collapsed.summary,width,height),label+" collapse hid session safety");
            await page.evaluate(()=>{document.body.classList.add("tools-open","keyboard-selected");document.querySelector("#view-tools").hidden=false;document.querySelector("#virtual-keyboard").hidden=false;});
            const keyboard=await measure();
            assert(inside(keyboard.frame,width,height)&&inside(keyboard.tools,width,height)&&keyboard.frame.bottom<=keyboard.tools.y+1,label+" keyboard dock overlays video");
            assert(keyboard.frame.h>=Math.min(64,height*.2),label+" no picture above keyboard");
            await page.evaluate(()=>{document.body.classList.remove("keyboard-selected");document.querySelector("#virtual-keyboard").hidden=true;});
        }
        assert.deepEqual(errors,[]);assert.deepEqual(outside,[]);assert.deepEqual(sockets,[]);
        await context.close();
    }
    console.log("PASS mobile viewer layout: eight locales, 32 portrait/landscape sizes, safe header, independent tool dock, collapse and keyboard; no media or native input");
}finally{await browser?.close();await new Promise(r=>server.close(r));}
