<script setup lang="ts">
import {ref,onMounted,onBeforeUnmount} from "vue";
import {invoke,isTauri} from "@tauri-apps/api/core";
import type {TextKey} from "./i18n";
const props=defineProps<{t:(key:TextKey)=>string;blocked:boolean}>();
const emit=defineEmits<{active:[boolean]}>();
type Build={version:string;tag:string|null;commit:string|null;platform:string;arch:string};
type Candidate={tag:string;prerelease:boolean;assets:{name:string;size:number;sha256:string|null}[]};
type Report={installed_tag:string|null;build_commit:string|null;status:string;candidate:Candidate|null;include_previews:boolean};
const build=ref<Build|null>(null),report=ref<Report|null>(null),previews=ref(true),running=ref(false),error=ref("");
const native=isTauri();let disposed=false;
const verification=ref(new Map<string,boolean>()),checkingAsset=ref<string|null>(null);
const canceledAsset=ref<string|null>(null);
function resetReport(){report.value=null;verification.value=new Map();canceledAsset.value=null;error.value="";}
const packageKind=(name:string):TextKey=>name.endsWith(".exe")||name.endsWith(".dmg")||name.endsWith(".deb")?"updatesInstaller":"updatesPortable";
const key=(status:string):TextKey=>({development:"updatesDevReport",update_available:"updatesAvailable",up_to_date:"updatesCurrent",installed_newer:"updatesNewer",no_compatible_release:"updatesNoRelease"} as Record<string,TextKey>)[status]??"updatesNoRelease";
onMounted(()=>{if(native)void invoke<Build>("build_info").then(b=>{if(!disposed){build.value=b;previews.value=!b.tag||b.tag.includes("-");}}).catch(e=>{if(!disposed)error.value=String(e);});});
onBeforeUnmount(()=>{disposed=true;if(running.value)emit("active",false);});
async function check(){
 if(!native||props.blocked||running.value)return;
 running.value=true;emit("active",true);resetReport();
 try{const r=await invoke<Report>("check_updates",{includePreviews:previews.value,confirmed:true});if(!disposed)report.value=r;}
 catch(e){if(!disposed)error.value=String(e);}
 finally{if(!disposed){running.value=false;emit("active",false);}}
}
async function verify(assetName:string){
 const tag=report.value?.candidate?.tag;
 if(!native||props.blocked||running.value||!tag)return;
 running.value=true;emit("active",true);checkingAsset.value=assetName;verification.value.delete(assetName);canceledAsset.value=null;error.value="";
 try{
  const result=await invoke<{asset:string;matches:boolean}|null>("verify_release_archive",{tag,assetName,confirmed:true});
  if(!disposed&&report.value?.candidate?.tag===tag){
   if(result?.asset===assetName)verification.value.set(assetName,result.matches);
   else if(result===null)canceledAsset.value=assetName;
  }
 }
 catch(e){if(!disposed)error.value=String(e);}
 finally{if(!disposed){checkingAsset.value=null;running.value=false;emit("active",false);}}
}
async function open(){if(!native||props.blocked||running.value)return;try{if(report.value?.candidate)await invoke("open_release",{tag:report.value.candidate.tag,confirmed:true});else await invoke("open_help",{target:"releases",confirmed:true});}catch(e){if(!disposed)error.value=String(e);}}
async function installGuide(){if(!native||props.blocked||running.value)return;try{await invoke("open_help",{target:"install",confirmed:true});}catch(e){if(!disposed)error.value=String(e);}}
</script>
<template>
<section class="panel">
 <header class="preview-head"><h2>{{ t("updatesTitle") }}</h2><button class="primary" :disabled="!native||blocked||running" @click="check">{{ t(running?"busy":"updatesCheck") }}</button></header>
 <p>{{ t("updatesNotice") }}</p>
 <div v-if="build" class="preference-row"><label>{{ t("updatesInstalled") }}</label><span>{{ build.tag??t("updatesDevelopment") }}<small v-if="build.commit" class="muted"> · {{ build.commit.slice(0,12) }}</small></span></div>
 <div v-if="build" class="preference-row"><label>{{ t("updatesPlatform") }}</label><span>{{ build.platform }} · {{ build.arch }}</span></div>
 <label class="check-label"><input type="checkbox" v-model="previews" :disabled="blocked||running" @change="resetReport"/>{{ t("updatesIncludePreviews") }}</label>
 <p v-if="error" role="alert" class="error">{{ error }}</p>
 <div v-if="report" class="field">
  <p role="status"><strong>{{ t(key(report.status)) }}</strong></p>
  <template v-if="report.candidate">
   <p>{{ report.candidate.tag }} · {{ t(report.candidate.prerelease?"updatesPreview":"updatesStable") }}</p>
   <div v-for="asset in report.candidate.assets" :key="asset.name" class="update-asset">
    <div class="update-asset-heading"><div><strong>{{ t(packageKind(asset.name)) }}</strong><div class="asset-name muted">{{ asset.name }}</div></div><span>{{ (asset.size/1048576).toFixed(1) }} MiB</span></div>
    <label v-if="asset.sha256" class="muted">SHA-256 ({{ t("updatesOfficialDigest") }})</label>
    <input v-if="asset.sha256" class="key-input" readonly :value="asset.sha256" @focus="($event.target as HTMLInputElement).select()"/>
    <p v-else class="muted">{{ t("updatesDigestUnavailable") }}</p>
    <button v-if="asset.sha256" :disabled="blocked||running" @click="verify(asset.name)">{{ t(checkingAsset===asset.name?"updatesVerifying":"updatesVerifyArchive") }}</button>
    <p v-if="verification.has(asset.name)" :class="verification.get(asset.name)?'muted':'error'" role="status">{{ t(verification.get(asset.name)?"updatesVerifyPassed":"updatesVerifyFailed") }}</p>
    <p v-else-if="canceledAsset===asset.name" class="muted" role="status">{{ t("updatesVerifyCanceled") }}</p>
   </div>
   <p class="muted">{{ t("updatesManual") }}</p>
  </template>
 </div>
 <div class="update-help"><button :disabled="!native||blocked||running" @click="open">{{ t("updatesOpen") }}</button><button :disabled="!native||blocked||running" @click="installGuide">{{ t("runtimeInstallGuide") }}</button></div>
</section>
</template>
