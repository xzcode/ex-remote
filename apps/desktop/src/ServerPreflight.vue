<script setup lang="ts">
import {computed,ref,watch,onBeforeUnmount} from "vue";
import {invoke,isTauri} from "@tauri-apps/api/core";
import type {TextKey} from "./i18n";
const props=defineProps<{t:(key:TextKey)=>string;url:string;serverId:string;caPath?:string;disabled:boolean}>();
const emit=defineEmits<{active:[boolean]}>();
type Report={verified:boolean;code:string;elapsed_ms:number;custom_ca:boolean;wss_ms:number|null;challenge_ms:number|null};
type ResultState="passed"|"failed"|"skipped";
const native=isTauri(),running=ref(false),report=ref<Report|null>(null),error=ref("");
const showJson=ref(false);
const exportText=computed(()=>{const r=report.value;return r?JSON.stringify({schema:1,verified:r.verified,code:r.code,elapsed_ms:r.elapsed_ms,custom_ca:r.custom_ca,wss_ms:r.wss_ms,challenge_ms:r.challenge_ms},null,2):"";});
let disposed=false,revision=0;
const ready=computed(()=>native&&!props.disabled&&!running.value&&props.url.trim().startsWith("wss://")&&/^[a-fA-F0-9]{64}$/.test(props.serverId.trim()));
const reasons:Record<string,TextKey>={
 endpoint_invalid:"preflightEndpointInvalid",ca_invalid:"preflightCaInvalid",tls_configuration:"preflightTlsConfig",
 connect_timeout:"preflightConnectTimeout",transport_or_tls:"preflightTransport",websocket_rejected:"preflightWsRejected",
 challenge_timeout:"preflightChallengeTimeout",challenge_invalid:"preflightChallengeInvalid",server_mismatch:"preflightPinMismatch"
};
const stateLabels:Record<ResultState,TextKey>={passed:"preflightPassed",failed:"preflightFailed",skipped:"preflightSkipped"};
const steps=computed(()=>{
 const r=report.value;if(!r)return [];
 const local=!["endpoint_invalid","ca_invalid","tls_configuration"].includes(r.code);
 const wss=local&&r.wss_ms!=null;
 return [
  {label:"preflightLocal" as TextKey,state:(local?"passed":"failed") as ResultState,ms:null},
  {label:"preflightWss" as TextKey,state:(local?(wss?"passed":"failed"):"skipped") as ResultState,ms:r.wss_ms},
  {label:"preflightChallenge" as TextKey,state:(wss?(r.verified?"passed":"failed"):"skipped") as ResultState,ms:r.challenge_ms}
 ];
});
watch([()=>props.url,()=>props.serverId,()=>props.caPath],()=>{revision++;report.value=null;showJson.value=false;error.value="";});
onBeforeUnmount(()=>{disposed=true;revision++;if(running.value)emit("active",false);});
async function check(){
 if(!ready.value)return;running.value=true;emit("active",true);report.value=null;showJson.value=false;error.value="";
 const r=revision;
 try{const value=await invoke<Report>("server_preflight",{url:props.url.trim(),serverId:props.serverId.trim(),caPath:props.caPath?.trim()||null,confirmed:true});if(!disposed&&r===revision)report.value=value;}
 catch(e){if(!disposed&&r===revision)error.value=String(e);}
 finally{if(!disposed){running.value=false;emit("active",false);}}
}
</script>
<template>
 <div class="field">
  <button :disabled="!ready" @click="check">{{ t(running?"busy":"serverCheck") }}</button>
  <p class="muted">{{ t("serverCheckNotice") }}</p>
  <section v-if="report" class="preflight-report" :aria-label="t('serverCheck')" role="status">
   <header><strong>{{ t(report.verified?"serverCheckPassed":"preflightFailed") }}</strong><span>{{ report.elapsed_ms }} ms</span></header>
   <p class="muted">{{ t(report.custom_ca?"preflightPrivateCa":"preflightPublicCa") }}</p>
   <div v-for="step in steps" :key="step.label" class="preflight-step" :data-state="step.state"><span>{{ t(step.label) }}</span><strong>{{ t(stateLabels[step.state]) }}</strong><span v-if="step.ms!==null">{{ step.ms }} ms</span></div>
   <p v-if="!report.verified" class="error">{{ t(reasons[report.code]??"preflightTransport") }}</p>
   <button :disabled="running" @click="showJson=!showJson">{{ t(showJson?"runtimeHideReport":"runtimeShowReport") }}</button>
   <textarea v-if="showJson" class="runtime-report" :value="exportText" readonly rows="8" :aria-label="t('runtimeShowReport')" @focus="($event.target as HTMLTextAreaElement).select()"/>

  </section>
  <p v-if="error" class="error" role="alert">{{ error }}</p>
 </div>
</template>
