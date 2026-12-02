<script setup lang="ts">
import {computed,ref,onMounted,onBeforeUnmount} from "vue";
import {invoke,isTauri} from "@tauri-apps/api/core";
import type {TextKey} from "./i18n";
const props=defineProps<{t:(key:TextKey)=>string;blocked:boolean}>();
const emit=defineEmits<{active:[boolean]}>();
type Build={version:string;tag:string|null;commit:string|null;platform:string;arch:string};
type Asset={name:string;size:number;sha256:string|null};
type Candidate={tag:string;prerelease:boolean;assets:Asset[];evidence:Asset[]};
type Report={installed_tag:string|null;build_commit:string|null;status:string;candidate:Candidate|null;include_previews:boolean};
type SetResult={tag:string;asset:string;commit:string;package_matches:boolean;official_records_matched:boolean;publisher_authenticated:boolean};
const build=ref<Build|null>(null),report=ref<Report|null>(null),previews=ref(true),running=ref(false),error=ref("");
const native=isTauri();let disposed=false,channelTouched=false;
const verification=ref(new Map<string,boolean>()),setResults=ref(new Map<string,{matches:boolean;commit:string}>());
const checkingAsset=ref<string|null>(null),checkingSet=ref(false),canceledAsset=ref<string|null>(null);
const checkedAt=ref("");
const candidate=computed(()=>report.value?.candidate??null);
const officialRecordsReady=computed(()=>!!candidate.value?.prerelease&&/^v\d+\.\d+\.\d+-alpha\.\d+$/.test(candidate.value.tag)
 &&["SHA256SUMS.txt","RELEASE_BUILD.json"].every(name=>candidate.value!.evidence.some(a=>a.name===name&&!!a.sha256)));
const files=computed(()=>[...(candidate.value?.assets??[]),...(candidate.value?.evidence??[])]);
function resetReport(){report.value=null;verification.value=new Map();setResults.value=new Map();canceledAsset.value=null;checkedAt.value="";error.value="";}
function changeChannel(){channelTouched=true;resetReport();}
const isRecord=(name:string)=>name==="SHA256SUMS.txt"||name==="RELEASE_BUILD.json";
const packageKind=(name:string):TextKey=>isRecord(name)?"updatesEvidenceFile":name.endsWith(".exe")||name.endsWith(".dmg")||name.endsWith(".deb")?"updatesInstaller":"updatesPortable";
const key=(status:string):TextKey=>({development:"updatesDevReport",update_available:"updatesAvailable",up_to_date:"updatesCurrent",installed_newer:"updatesNewer",no_compatible_release:"updatesNoRelease"} as Record<string,TextKey>)[status]??"updatesNoRelease";
const canAct=computed(()=>native&&!props.blocked&&!running.value);
onMounted(()=>{if(native)void invoke<Build>("build_info").then(b=>{if(!disposed){build.value=b;if(!channelTouched&&!report.value&&!running.value)previews.value=!b.tag||b.tag.includes("-");}}).catch(e=>{if(!disposed)error.value=String(e);});});
onBeforeUnmount(()=>{disposed=true;if(running.value)emit("active",false);});
async function task(work:()=>Promise<void>){
 if(!canAct.value)return;
 running.value=true;emit("active",true);error.value="";
 try{await work();}catch(e){if(!disposed)error.value=String(e);}
 finally{if(!disposed){checkingAsset.value=null;checkingSet.value=false;running.value=false;emit("active",false);}}
}
function check(){return task(async()=>{
 resetReport();
 const r=await invoke<Report>("check_updates",{includePreviews:previews.value,confirmed:true});
 if(!disposed){report.value=r;checkedAt.value=new Date().toLocaleString();}
});}
function verify(assetName:string){
 const tag=candidate.value?.tag;if(!tag)return;
 return task(async()=>{
  checkingAsset.value=assetName;verification.value.delete(assetName);canceledAsset.value=null;
  if(isRecord(assetName))setResults.value.clear();else setResults.value.delete(assetName);
  const result=await invoke<{asset:string;matches:boolean}|null>("verify_release_archive",{tag,assetName,confirmed:true});
  if(!disposed&&candidate.value?.tag===tag){
   if(result?.asset===assetName)verification.value.set(assetName,result.matches);
   else if(result===null)canceledAsset.value=assetName;
  }
 });
}
function verifySet(assetName:string){
 const tag=candidate.value?.tag;if(!tag||!officialRecordsReady.value)return;
 return task(async()=>{
  checkingAsset.value=assetName;checkingSet.value=true;setResults.value.clear();verification.value.clear();canceledAsset.value=null;
  const result=await invoke<SetResult|null>("verify_release_set",{tag,assetName,confirmed:true});
  if(!disposed&&candidate.value?.tag===tag){
   if(result?.asset===assetName&&result.tag===tag&&result.official_records_matched&&!result.publisher_authenticated){
    setResults.value.set(assetName,{matches:result.package_matches,commit:result.commit});
    verification.value.set(assetName,result.package_matches);
   }else if(result===null)canceledAsset.value=assetName;
   else throw Error(props.t("updatesInvalidResult"));
  }
 });
}
function download(assetName:string){
 const tag=candidate.value?.tag;if(!tag)return;
 return task(async()=>{await invoke("open_release_asset",{tag,assetName,confirmed:true});});
}
async function open(){if(!canAct.value)return;try{if(candidate.value)await invoke("open_release",{tag:candidate.value.tag,confirmed:true});else await invoke("open_help",{target:"releases",confirmed:true});}catch(e){if(!disposed)error.value=String(e);}}
async function installGuide(){if(!canAct.value)return;try{await invoke("open_help",{target:"install",confirmed:true});}catch(e){if(!disposed)error.value=String(e);}}
</script>
<template>
<section class="panel update-panel">
 <header class="preview-head"><h2>{{ t("updatesTitle") }}</h2><button class="primary" :disabled="!canAct" @click="check">{{ t(running?"busy":"updatesCheck") }}</button></header>
 <p>{{ t("updatesNotice") }}</p>
 <div v-if="build" class="preference-row"><label>{{ t("updatesInstalled") }}</label><span>{{ build.tag??t("updatesDevelopment") }}<small v-if="build.commit" class="muted"> · {{ build.commit.slice(0,12) }}</small></span></div>
 <div v-if="build" class="preference-row"><label>{{ t("updatesPlatform") }}</label><span>{{ build.platform }} · {{ build.arch }}</span></div>
 <label class="check-label"><input type="checkbox" v-model="previews" :disabled="blocked||running" @change="changeChannel"/>{{ t("updatesIncludePreviews") }}</label>
 <p class="muted">{{ t("updatesMetadataNotice") }}</p>
 <p v-if="error" role="alert" class="error">{{ error }}</p>
 <div v-if="report" class="field">
  <p role="status"><strong>{{ t(key(report.status)) }}</strong><span v-if="checkedAt" class="muted"> · {{ checkedAt }}</span></p>
  <template v-if="candidate">
   <p>{{ candidate.tag }} · {{ t(candidate.prerelease?"updatesPreview":"updatesStable") }}</p>
   <div v-for="asset in files" :key="asset.name" class="update-asset">
    <div class="update-asset-heading"><div><strong>{{ t(packageKind(asset.name)) }}</strong><div class="asset-name muted">{{ asset.name }}</div></div><span>{{ isRecord(asset.name)?asset.size.toLocaleString()+" B":(asset.size/1048576).toFixed(1)+" MiB" }}</span></div>
    <label v-if="asset.sha256" class="muted">SHA-256 ({{ t("updatesOfficialDigest") }})</label>
    <input v-if="asset.sha256" class="key-input" readonly :value="asset.sha256" @focus="($event.target as HTMLInputElement).select()"/>
    <p v-else class="muted">{{ t("updatesDigestUnavailable") }}</p>
    <div class="actions update-asset-actions">
     <button :disabled="!canAct" @click="download(asset.name)">{{ t("updatesDownloadFile") }}</button>
     <button v-if="asset.sha256" :disabled="!canAct" @click="verify(asset.name)">{{ t(checkingAsset===asset.name&&!checkingSet?"updatesVerifying":"updatesVerifyArchive") }}</button>
     <button v-if="!isRecord(asset.name)&&asset.sha256&&officialRecordsReady" :disabled="!canAct" @click="verifySet(asset.name)">{{ t(checkingAsset===asset.name&&checkingSet?"updatesVerifying":"updatesVerifySet") }}</button>
    </div>
    <p v-if="setResults.has(asset.name)" :class="setResults.get(asset.name)?.matches?'muted':'error'" role="status">{{ t(setResults.get(asset.name)?.matches?"updatesSetPassed":"updatesVerifyFailed") }}<span v-if="setResults.get(asset.name)?.matches"> · {{ setResults.get(asset.name)?.commit.slice(0,12) }}</span></p>
    <p v-else-if="verification.has(asset.name)" :class="verification.get(asset.name)?'muted':'error'" role="status">{{ t(verification.get(asset.name)? "updatesVerifyPassed":"updatesVerifyFailed") }}</p>
    <p v-else-if="canceledAsset===asset.name" class="muted" role="status">{{ t("updatesVerifyCanceled") }}</p>
   </div>
   <p class="muted">{{ t(officialRecordsReady?"updatesSetNotice":"updatesSetUnavailable") }}</p>
   <p v-if="verification.size" class="muted">{{ t("updatesVerificationScope") }}</p>
   <p class="muted">{{ t("updatesManual") }}</p>
  </template>
 </div>
 <div class="update-help"><button :disabled="!canAct" @click="open">{{ t("updatesOpen") }}</button><button :disabled="!canAct" @click="installGuide">{{ t("runtimeInstallGuide") }}</button></div>
</section>
</template>
