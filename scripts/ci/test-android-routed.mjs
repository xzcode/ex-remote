// Actual Android native Activity -> existing Rust WSS/GStreamer inert host.
// Run only inside the dedicated fresh emulator's owning CI step. No screen
// capture, OS event injection, shared secrets or public network listener.
import assert from "node:assert/strict";
import {spawn,execFile} from "node:child_process";
import {promisify} from "node:util";
import {once} from "node:events";
import {createInterface} from "node:readline";
import {mkdtempSync,readFileSync,writeFileSync,rmSync} from "node:fs";
import {tmpdir} from "node:os";
import path from "node:path";
import {randomBytes,createHash} from "node:crypto";
import {fileURLToPath} from "node:url";
import {freePort,certificates,ready,stopChild} from "../../apps/web/wss-test-support.mjs";

assert.equal(process.env.RUNNER_ENVIRONMENT,"github-hosted");
assert.equal(process.env.REMOTE_EX_ANDROID_ROUTE_FIXTURE,"1");
assert.deepEqual(process.argv.slice(2),["emulator-5554"]);
const adb=async(args,timeout=15000)=>(await promisify(execFile)("adb",["-s","emulator-5554",...args],{timeout,maxBuffer:256*1024,encoding:"utf8"})).stdout;
assert.equal((await adb(["shell","getprop","ro.kernel.qemu"])).trim(),"1");
assert.equal((await adb(["shell","getprop","ro.build.version.sdk"])).trim(),"26");
const fixture="com.remoteex.mobile.test/com.remoteex.mobile.OfflineSmoke";
async function instrument(mode,values={}){
    const args=["shell","am","instrument","-w","-r","-e","expectation",mode];
    for(const [k,v] of Object.entries(values))args.push("-e",k,v);
    const output=await adb([...args,fixture],110000);
    if(!/^INSTRUMENTATION_CODE: -1\s*$/m.test(output)||output.includes("FAIL REMOTE EX ANDROID")){
        const fail=output.split("\n").find(s=>s.includes("FAIL REMOTE EX ANDROID"));
        throw Error("Android routed instrumentation failed: "+(fail??"missing success code").slice(0,400));
    }
    return output;
}
function reader(child){
    const lines=createInterface({input:child.stdout})[Symbol.asyncIterator]();
    return async(prefix,limit=15000)=>{
        let timer;
        try{
            const line=await Promise.race([lines.next(),new Promise((_,reject)=>{timer=setTimeout(()=>reject(Error("Inert host output timeout: "+prefix)),limit);})]);
            assert(!line.done&&line.value.length<=1024&&line.value.startsWith(prefix),"Unexpected inert host output for "+prefix);
            return line.value;
        }finally{clearTimeout(timer);}
    };
}
const repo=fileURLToPath(new URL("../../",import.meta.url));
const root=mkdtempSync(path.join(tmpdir(),"rex-android-route-"));
let host,server,port,reverse=false;
try{
    const enrolled=await instrument("route-enroll");
    const match=enrolled.match(/^ANDROID_ROUTE_ENROLL ([0-9a-f]{64}) ([0-9a-f]{64})\s*$/m);
    assert(match,"Native fixture enrollment evidence missing");
    const [,controllerId,controllerKey]=match;
    assert.equal(createHash("sha256").update(Buffer.from(controllerKey,"hex")).digest("hex"),controllerId);
    const cert=certificates(root);
    port=await freePort();
    const endpoint="wss://127.0.0.1:"+port+"/v1/ws";
    const serverId=randomBytes(32).toString("hex");
    const env=Object.fromEntries(Object.entries(process.env).filter(([k])=>!k.startsWith("REMOTE_EX_")));
    host=spawn(path.join(repo,"crates/media/target/debug/browser_control_fixture"),["--host",endpoint,serverId,"--ca",cert.ca,"--android"],{env,stdio:["pipe","pipe","inherit"]});
    const exited=once(host,"exit");exited.catch(()=>{});
    const read=reader(host),hostKey=(await read("KEY ")).slice(4);
    assert.match(hostKey,/^[0-9a-f]{64}$/);
    const hostId=createHash("sha256").update(Buffer.from(hostKey,"hex")).digest("hex");
    const allow=path.join(root,"allowed.txt");
    writeFileSync(allow,[hostId,controllerId].join("\n")+"\n",{mode:0o600});
    Object.assign(env,{REMOTE_EX_SIGNAL_BIND:"127.0.0.1:"+port,REMOTE_EX_TLS_CERT:cert.cert,REMOTE_EX_TLS_KEY:cert.key,REMOTE_EX_SERVER_ID:serverId,REMOTE_EX_ALLOWED_DEVICES_FILE:allow});
    server=spawn(path.join(repo,"target/debug/remote-ex-rendezvous"),[],{env,stdio:["ignore","pipe","inherit"]});
    await ready(server);
    // WSS loopback via adb reverse. ICE remains real UDP negotiation.
    const mapping="tcp:"+port;
    await adb(["reverse","--no-rebind",mapping,mapping]);reverse=true;
    host.stdin.write("REGISTER TEST\n");
    assert.equal(await read("ONLINE "),"ONLINE "+hostId);
    await read("PEER_KEY ");host.stdin.write(controllerKey+"\n");
    await read("CONSENT (type ALLOW BROWSER INERT TEST;");host.stdin.write("ALLOW BROWSER INERT TEST\n");
    const result=await instrument("route-control",{endpoint,server:serverId,host:hostKey,device:controllerId,ca:readFileSync(cert.ca).toString("base64")});
    assert(result.includes("PASS EX REMOTE ANDROID ROUTED CONTROL:"));
    await read("CONNECTED BROWSER INERT CONTROL");
    await read("BROWSER_INERT_CHORD_VERIFIED");
    await read("BROWSER_INERT_RELEASE_VERIFIED");
    await read("PASS BROWSER INERT CONTROL:");
    let timer;
    try{const [code]=await Promise.race([exited,new Promise((_,reject)=>{timer=setTimeout(()=>reject(Error("Inert host exit timeout")),10000);})]);assert.equal(code,0);}
    finally{clearTimeout(timer);}
    console.log("PASS Android API26 routed native control: exact enrolled WSS/Noise/SDP/DTLS, CPU-rendered synthetic desktop, approved touch/keyboard/scroll, host-confirmed release and close");
}finally{
    if(reverse)await adb(["reverse","--remove","tcp:"+port]).catch(()=>{});
    await stopChild(host);await stopChild(server);
    rmSync(root,{recursive:true,force:true});
}
