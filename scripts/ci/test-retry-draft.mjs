import assert from "node:assert/strict";
import {captureRetryDraft,retryDeviceCode} from "../../apps/desktop/src/retry-draft.ts";
const current={code:"a123456789abcdef0000",url:"wss://example.invalid/v1/ws",serverId:"a".repeat(64),caPath:"",role:"controller",mode:"control",passwordMode:true,official:true,relay:false,quality:"balanced",extended:false,persistent:false};
const draft=captureRetryDraft({...current,password:"must-not-be-retained",approved:true});
assert(draft);
assert.equal("password" in draft,false);
assert.equal("approved" in draft,false);
assert.equal(retryDeviceCode(draft,current),current.code);
for(const [key,value] of Object.entries({code:"b".repeat(20),url:"wss://other.invalid/v1/ws",serverId:"b".repeat(64),caPath:"other.pem",role:"host",mode:"view",passwordMode:false,official:false,relay:true,quality:"high",extended:true,persistent:true})){
    assert.equal(retryDeviceCode(draft,{...current,[key]:value}),null,key);
}
assert.equal(captureRetryDraft({...current,mode:"file"}),null);
assert.equal(captureRetryDraft({...current,code:"invalid"}),null);
assert.equal(retryDeviceCode(null,current),null);
console.log("PASS retry draft is exact-scope, memory-only and excludes passwords/approval");
