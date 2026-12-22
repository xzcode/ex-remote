// Render the actual compiled Vue frontend in a disposable browser.
// No native Tauri bridge, mock online devices, real connection records,
// server registration, or desktop access. This is layout/navigation only.
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import path from "node:path";
import http from "node:http";
import {fileURLToPath} from "node:url";
import {createRequire} from "node:module";
const require=createRequire(new URL("../../apps/web/package.json",import.meta.url));
const {chromium}=require("playwright");
const root=fileURLToPath(new URL("../../apps/desktop/dist/",import.meta.url));
const routes=new Map([["/",["index.html","text/html; charset=utf-8"]],["/ex-brand.png",["ex-brand.png","image/png"]]]);
for(const item of await fs.readdir(path.join(root,"assets"),{withFileTypes:true})){
    assert(item.isFile()&&!item.isSymbolicLink());
    const type=item.name.endsWith(".js")?"text/javascript":item.name.endsWith(".css")?"text/css":item.name.endsWith(".svg")?"image/svg+xml":null;
    if(type)routes.set("/assets/"+item.name,["assets/"+item.name,type]);
}
const server=http.createServer(async(req,res)=>{
    const item=routes.get(req.url);
    if(req.method!=="GET"||!item){res.writeHead(404);res.end();return;}
    try{const bytes=await fs.readFile(path.join(root,item[0]));res.writeHead(200,{"Content-Type":item[1],"Cache-Control":"no-store"});res.end(bytes);}
    catch{res.writeHead(500);res.end();}
});
await new Promise((resolve,reject)=>{server.once("error",reject);server.listen(0,"127.0.0.1",resolve);});
const url="http://127.0.0.1:"+server.address().port;
let browser;
try{
    const out=process.env.REMOTE_EX_UI_PREVIEW_DIR;
    if(out)await fs.mkdir(out,{recursive:true});
    browser=await chromium.launch({headless:true,args:["--disable-background-networking"]});
    const context=await browser.newContext({locale:"en-US",colorScheme:"light",viewport:{width:1180,height:760}});
    const page=await context.newPage(),errors=[],outside=[],sockets=[];
    page.on("pageerror",e=>errors.push(e.name));page.on("websocket",()=>sockets.push("unexpected"));
    await context.route("**/*",r=>{if(new URL(r.request().url()).origin!==url){outside.push("unexpected");return r.abort();}return r.continue();});
    await page.goto(url);
    await page.evaluate(()=>{
        localStorage.setItem("remote-ex.language","en");
        localStorage.setItem("remote-ex.theme","black");
    });
    await page.reload();
    await page.waitForFunction(()=>document.documentElement.dataset.theme==="black"&&document.documentElement.lang==="en");
    assert.equal(await page.evaluate(()=>localStorage.getItem("remote-ex.theme")),"black");
    assert.equal(await page.evaluate(()=>localStorage.getItem("remote-ex.language")),"en");
    // Restore the original light-theme layout baseline for this fixture.
    await page.evaluate(()=>localStorage.setItem("remote-ex.theme","light"));
    await page.reload();
    await page.waitForFunction(()=>document.documentElement.dataset.theme==="light");
    const nav=page.getByRole("navigation",{name:"Workspace"});
    const goto=label=>nav.getByRole("button",{name:label,exact:true}).click();
    const fits=()=>page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1&&document.querySelector(".body").scrollWidth<=document.querySelector(".body").clientWidth+1);
    const snap=async name=>{if(out)await page.screenshot({path:path.join(out,name+".png"),animations:"disabled"});};
    await page.getByRole("heading",{name:"Ready to connect"}).waitFor();
    assert.equal(await page.title(),"EX Remote");
    await page.locator(".brand img").evaluate(img=>img.decode());
    assert(await page.locator(".brand img").evaluate(img=>img.naturalWidth>0));
    assert(await page.locator("#quick-device-code").isVisible());
    assert(await page.getByRole("button",{name:"Connect by device ID",exact:true}).isDisabled());
    assert.equal(await page.locator(".quick-invitation").getAttribute("open"),null);
    await page.locator(".quick-invitation summary").click();
    assert(await page.locator("#quick-invite").isVisible());
    assert(await page.getByRole("button",{name:"Review invitation",exact:true}).isDisabled());
    await page.locator(".quick-invitation summary").click();
    assert(await page.locator(".first-use").getByRole("heading",{name:"Getting started"}).isVisible());
    await page.locator(".first-use-steps button").first().click();
    const readiness=page.locator(".readiness-panel");
    assert(await readiness.getByRole("heading",{name:"Platform readiness"}).isVisible());
    assert(await readiness.getByRole("button",{name:"Check platform"}).isDisabled());
    await goto("Remote control");
    assert(await fits());await snap("desktop-home-light");
    const code=page.locator("#quick-device-code"),quickButton=page.getByRole("button",{name:"Connect by device ID",exact:true});
    await code.fill("abcd-1234-abcd-1234-abcg");
    assert.equal(await code.getAttribute("aria-invalid"),"true");
    assert(await page.locator("#quick-code-error").isVisible());assert(await quickButton.isDisabled());
    await code.fill("ABCD 1234 ABCD 1234 ABCD");
    assert.equal(await code.getAttribute("aria-invalid"),"false");assert(await quickButton.isEnabled());
    await page.getByRole("button",{name:"Control screen",exact:true}).click();
    await code.press("Enter");
    assert.equal(await page.locator(".lan-panel:visible [data-server-choice=official]").getAttribute("aria-pressed"),"true");
    assert(await page.locator(".lan-panel:visible").getByText("Device code (20 characters)",{exact:true}).isVisible());
    assert.equal(await page.locator(".lan-panel:visible input[placeholder=\"wss://…/v1/ws\"]").count(),0);
    const quickPanel=page.locator("#session-panel-1"),connectionMode=quickPanel.locator("select").filter({has:page.locator('option[value="control"]')});
    assert.equal(await connectionMode.inputValue(),"control");
    assert.equal(await page.locator("#connection-code-0").inputValue(),"abcd-1234-abcd-1234-abcd");
    assert(await page.locator("#connection-password-0").evaluate(el=>document.activeElement===el));
    assert.equal(await quickPanel.locator(".connection-checklist li[data-ready=true]").count(),1);
    await page.locator("#connection-password-0").fill("local UI fixture password");
    const consent=quickPanel.getByRole("checkbox",{name:"I approve the selected screen view/control scope for this password attempt."});
    await consent.check();
    assert.equal(await quickPanel.locator(".connection-checklist li[data-ready=true]").count(),3);
    assert(await quickPanel.getByRole("button",{name:"Start password connection",exact:true}).isDisabled());
    await connectionMode.selectOption("view");
    assert.equal(await page.locator("#connection-password-0").inputValue(),"");assert(!(await consent.isChecked()));
    assert.equal(await page.locator("#connection-code-0").inputValue(),"abcd-1234-abcd-1234-abcd");
    assert(!(await page.evaluate(()=>JSON.stringify(localStorage))).includes("abcd"));
    assert(!(await page.evaluate(()=>JSON.stringify(localStorage))).includes("fixture password"));
    await quickPanel.locator(".connection-checklist").scrollIntoViewIfNeeded();
    await snap("desktop-quick-connection");
    // Custom-server readiness must use the same local-format gates as Start.
    // A configured private CA remains unverified until the native connection.
    await quickPanel.locator("[data-server-choice=custom]").click();
    await quickPanel.getByRole("checkbox",{name:"Device ID + password",exact:true}).check();
    const serverUrl=page.locator("#connection-url-0"),serverId=page.locator("#connection-server-id-0");
    const urlItem=quickPanel.locator(".connection-checklist li").filter({hasText:"WSS address uses /v1/ws"});
    const idItem=quickPanel.locator(".connection-checklist li").filter({hasText:"Server ID is 64 hex characters"});
    await page.locator("#connection-code-0").fill("abcd-1234-abcd-1234-abcd");
    await page.locator("#connection-password-0").fill("local UI fixture password");await consent.check();
    assert.equal(await quickPanel.locator(".connection-checklist li[data-ready=false]").count(),2);
    for(const invalid of ["ws://relay.example.invalid/v1/ws","wss://","wss://relay.example.invalid/other","wss://name:secret@relay.example.invalid/v1/ws","wss://relay.example.invalid/v1/ws?","wss://relay.example.invalid/v1/ws#part"]){
        await serverUrl.fill(invalid);assert.equal(await urlItem.getAttribute("data-ready"),"false",invalid);
    }
    await serverUrl.fill("wss://relay.example.invalid:47822/v1/ws");assert.equal(await urlItem.getAttribute("data-ready"),"true");
    for(const invalid of ["0".repeat(64),"g".repeat(64),"a".repeat(63)]){
        await serverId.fill(invalid);assert.equal(await idItem.getAttribute("data-ready"),"false");
    }
    await serverId.fill("ab".repeat(32));assert.equal(await idItem.getAttribute("data-ready"),"true");
    await page.locator("#connection-code-0").fill("abcd-1234-abcd-1234-abcd");
    await page.locator("#connection-password-0").fill("local UI fixture password");await consent.check();
    assert.equal(await quickPanel.locator(".connection-checklist li[data-ready=true]").count(),5);
    await page.locator("#connection-ca-0").fill("/not-read-by-browser/local-ca.pem");
    assert(!(await consent.isChecked()));await consent.check();
    assert(await quickPanel.getByText("Only the address and ID formats are checked here. The CA certificate, server identity and availability are checked when connecting.",{exact:true}).isVisible());
    assert(await quickPanel.getByRole("button",{name:"Start password connection",exact:true}).isDisabled());
    await quickPanel.locator(".connection-checklist").scrollIntoViewIfNeeded();await snap("desktop-custom-connection");
    await goto("Remote control");
    assert.equal(await code.inputValue(),"");
    await goto("Trusted devices");assert(await page.getByRole("heading",{name:"Choose a saved server"}).isVisible());assert(await page.locator("#workspace-server-id").isDisabled());
    await goto("Connection history");assert(await page.getByRole("heading",{name:"Connection history",exact:true}).isVisible());
    await goto("File transfer");
    const fileMode=page.locator(".lan-panel:visible select").filter({has:page.locator('option[value="file"]')});
    assert.equal(await fileMode.inputValue(),"file");assert(await fits());await snap("desktop-file-connection");
    assert(await page.locator(".file-mode-bar:visible").isVisible());
    assert(await page.locator(".transfer-panes:visible").getByText("Local device",{exact:true}).isVisible());
    assert(await page.locator(".transfer-panes:visible").getByText("Remote device",{exact:true}).isVisible());
    await page.locator(".file-mode-bar:visible button").nth(3).click();assert.equal(await fileMode.inputValue(),"catalog_batch");
    const slots=page.locator(".session-tabs button");
    assert.equal(await slots.count(),3);
    assert.equal(await slots.nth(0).getAttribute("aria-selected"),"true");
    assert.match(await slots.nth(0).textContent(),/batch download/i);
    await slots.nth(0).focus();await slots.nth(0).press("ArrowRight");assert.equal(await slots.nth(1).getAttribute("aria-selected"),"true");
    assert(await slots.nth(1).evaluate(el=>document.activeElement===el));
    assert.equal(await fileMode.inputValue(),"file");
    await slots.nth(1).press("End");assert.equal(await slots.nth(2).getAttribute("aria-selected"),"true");
    await slots.nth(2).press("ArrowRight");assert.equal(await slots.nth(0).getAttribute("aria-selected"),"true");
    await slots.nth(0).press("ArrowLeft");assert.equal(await slots.nth(2).getAttribute("aria-selected"),"true");
    await slots.nth(2).press("Home");assert.equal(await fileMode.inputValue(),"catalog_batch");
    assert.equal(await page.locator(".session-tabs [tabindex='0']").count(),1);
    assert.equal(await page.getByRole("tabpanel").count(),1);
    assert.equal(await slots.nth(0).getAttribute("aria-controls"),"session-panel-1");
    await page.locator(".file-mode-bar:visible button").first().click();assert.equal(await fileMode.inputValue(),"file");
    assert.match(await slots.nth(0).textContent(),/File transfer/i);
    const support=page.locator(".session-support");
    await support.locator("summary").click();
    assert(await support.getByRole("button",{name:"Collect local snapshot"}).isDisabled());
    assert(await support.getByRole("button",{name:"Clear report"}).isDisabled());
    assert.equal(await support.locator("textarea").count(),0);
    await support.locator("summary").click();
    assert.equal(await page.locator(".session-overview-head").textContent(),"SessionActive sessions: 0/3");
    await goto("Preferences");
    const updates=page.locator(".update-panel");
    assert(await updates.getByRole("heading",{name:"Version and updates"}).isVisible());
    assert(await updates.getByRole("button",{name:"Check for updates"}).isDisabled());
    assert(await updates.getByRole("button",{name:"Open official releases"}).isDisabled());
    assert.equal(await updates.locator(".update-asset").count(),0);
    const offline=page.locator(".offline-release");
    assert(await offline.getByRole("heading",{name:"Offline package verification"}).isVisible());
    assert(await offline.getByRole("button",{name:"Choose package"}).isDisabled());
    const library=page.locator(".profile-library");
    assert(await library.getByRole("heading",{name:"Server configuration library"}).isVisible());
    assert(await library.getByRole("button",{name:"Export JSON"}).isDisabled());
    assert(await library.getByRole("button",{name:"Open JSON to review"}).isDisabled());
    const query=library.getByRole("textbox",{name:"Search server name, address or ID"});
    await query.fill("local test");await library.getByRole("button",{name:"Clear search",exact:true}).click();
    assert.equal(await query.inputValue(),"");
    await page.locator("#theme").selectOption("gray");
    assert.equal(await page.locator("html").getAttribute("data-theme"),"gray");
    await goto("Remote control");await snap("desktop-home-gray");
    await goto("Preferences");await page.locator("#theme").selectOption("dark");await goto("Remote control");
    await snap("desktop-home-dark");
    await page.setViewportSize({width:620,height:720});assert(await fits());
    await snap("desktop-compact");
    for(const language of ["en","zh","de","fr","es","pt","ja","ko"]){
        await page.evaluate(language=>localStorage.setItem("remote-ex.language",language),language);await page.reload();
        await page.locator("#quick-device-code").waitFor();assert(await fits(),language+" compact home overflow");
        await page.locator("#quick-device-code").fill("abcd-1234-abcd-1234-abcd");
        await page.locator(".quick-connect button[type=submit]").click();
        assert(await fits(),language+" compact connection overflow");
        assert.equal(await page.locator("#connection-code-0").inputValue(),"abcd-1234-abcd-1234-abcd");
    }
    await page.evaluate(()=>{localStorage.setItem("remote-ex.language","zh");localStorage.setItem("remote-ex.theme","light");});
    await page.setViewportSize({width:1180,height:760});await page.reload();await page.locator("#quick-device-code").waitFor();await snap("desktop-home-zh");
    assert.deepEqual(errors,[]);assert.deepEqual(outside,[]);assert.deepEqual(sockets,[]);
    console.log("PASS M17 built desktop workspace: code validation/prefill, complete local server checklist, fresh password and consent, no draft persistence, keyboard session switching, eight-locale compact layouts, existing navigation and native-only refusal; no native session");
}finally{await browser?.close();await new Promise(r=>server.close(r));}
