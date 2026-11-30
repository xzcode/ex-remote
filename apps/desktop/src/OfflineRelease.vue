<script setup lang="ts">
import {ref,onBeforeUnmount} from "vue";
import {invoke,isTauri} from "@tauri-apps/api/core";
import type {TextKey} from "./i18n";
const props=defineProps<{t:(key:TextKey)=>string;blocked:boolean}>();
const emit=defineEmits<{active:[boolean]}>();
type Report={tag:string;commit:string;asset:string;size:number;sha256:string;package_matches:boolean;recorded_workflows:number;platform:string;compatible_with_local_platform:boolean;publisher_authenticated:boolean};
const native=isTauri(),running=ref(false),report=ref<Report|null>(null),error=ref(""),canceled=ref(false);
let disposed=false;
async function verify(){
 if(!native||props.blocked||running.value)return;
 running.value=true;emit("active",true);report.value=null;error.value="";canceled.value=false;
 try{
  const value=await invoke<Report|null>("verify_offline_release",{confirmed:true});
  if(!disposed){report.value=value;canceled.value=value===null;}
 }catch(e){if(!disposed)error.value=String(e);}
 finally{if(!disposed){running.value=false;emit("active",false);}}
}
onBeforeUnmount(()=>{disposed=true;if(running.value)emit("active",false);});
</script>
<template>
 <section class="panel offline-release">
  <header class="preview-head"><h2>{{ t("offlineReleaseTitle") }}</h2><button class="primary" :disabled="!native||blocked||running" @click="verify">{{ t(running?"updatesVerifying":"offlineReleaseChoose") }}</button></header>
  <p>{{ t("offlineReleaseNotice") }}</p>
  <p class="muted">{{ t("offlineReleaseLimit") }}</p>
  <p v-if="!native" class="muted">{{ t("browser") }}</p>
  <p v-if="error" role="alert" class="error">{{ error }}</p>
  <p v-if="canceled" role="status" class="muted">{{ t("updatesVerifyCanceled") }}</p>
  <section v-if="report" class="update-asset" role="status">
   <strong :class="report.package_matches?'':'error'">{{ t(report.package_matches?"offlineReleaseMatches":"offlineReleaseMismatch") }}</strong>
   <div class="asset-name">{{ report.asset }}</div>
   <div class="preference-row"><label>{{ t("offlineReleaseRevision") }}</label><span>{{ report.tag }} · {{ report.commit.slice(0,12) }}</span></div>
   <div class="preference-row"><label>{{ t("updatesPlatform") }}</label><span>{{ report.platform }} · {{ (report.size/1048576).toFixed(1) }} MiB</span></div>
   <div class="preference-row"><label>{{ t("offlineReleaseWorkflows") }}</label><span>{{ report.recorded_workflows }}</span></div>
   <p v-if="!report.compatible_with_local_platform" class="error">{{ t("offlineReleaseWrongPlatform") }}</p>
   <input readonly :value="report.sha256" class="key-input" aria-label="SHA-256" @focus="($event.target as HTMLInputElement).select()"/>
   <p class="muted">{{ t("offlineReleaseUntrusted") }}</p>
  </section>
 </section>
</template>
