<script setup lang="ts">
import {computed,ref,onBeforeUnmount} from "vue";
import {invoke,isTauri} from "@tauri-apps/api/core";
import type {TextKey} from "./i18n";
type Evidence={
 slot:number|null;stage:string;profile:string;active:boolean;worker_running:boolean;
 input_release_observed:boolean;extended:boolean;privacy_paused:boolean;service_running:boolean;
 route:"direct"|"relay"|null;decoded_fps:number|null;decoded_bps:number|null;
 network_bps:number|null;rtt_ms:number|null;loss_pct:number|null;
 transfer_done:number|null;transfer_total:number|null;transfer_verified:boolean;
 transfer_paused:boolean;checkpoint_saved:number|null;resume_offset:number|null;
};
type Registration={stage:string;active:boolean;retries:number;heartbeats:number;declined_requests:number};
type Report={schema:number;app_version:string;platform:string;architecture:string;build_commit:string|null;lan:Evidence;routed:Evidence[];registration:Registration};
const props=defineProps<{t:(key:TextKey)=>string;blocked?:boolean}>();
const native=isTauri(),busy=ref(false),report=ref<Report|null>(null),captured=ref(""),showJson=ref(false),error=ref(false);
let disposed=false;
const stageKeys:Record<string,TextKey>={idle:"lanIdle",starting:"lanStarting",awaiting_approval:"lanAwaiting",connecting:"lanConnecting",listening:"lanListening",connected:"routedConnected",stopping:"controlStopping",passed:"controlEnded",failed:"lanFailed",canceled:"lanCanceled",offline:"presenceOffline",online:"presenceOnline",reconnecting:"presenceReconnecting"};
const stageLabel=(stage:string)=>props.t(stageKeys[stage]??"sessionStatusUnavailable");
const sessions=computed(()=>report.value?[report.value.lan,...report.value.routed]:[]);
const json=computed(()=>report.value?JSON.stringify(report.value,null,2):"");
function clear(){report.value=null;captured.value="";showJson.value=false;error.value=false;}
async function collect(){
 if(!native||busy.value||props.blocked)return;
 clear();busy.value=true;
 try{
  const result=await invoke<Report>("session_support_report",{confirmed:true});
  if(!disposed){report.value=result;captured.value=new Date().toLocaleString();}
 }catch{if(!disposed)error.value=true;}
 finally{if(!disposed)busy.value=false;}
}
onBeforeUnmount(()=>{disposed=true;});
</script>
<template>
 <details class="panel session-support">
  <summary>{{ t("supportTitle") }}</summary>
  <div class="field">
   <p class="muted">{{ t("supportNotice") }}</p>
   <div class="actions"><button :disabled="!native||busy||blocked" @click="collect">{{ t(busy?"busy":"supportCollect") }}</button><button :disabled="busy||!report" @click="clear">{{ t("supportClear") }}</button></div>
   <p v-if="!native" class="muted">{{ t("browser") }}</p>
   <p v-if="error" class="error" role="alert">{{ t("supportUnavailable") }}</p>
   <template v-if="report">
    <p class="muted" role="status">{{ t("supportSnapshot") }} · {{ captured }}</p>
    <p class="muted">{{ report.platform }} / {{ report.architecture }} · {{ report.app_version }}<span v-if="report.build_commit"> · {{ report.build_commit.slice(0,12) }}</span></p>
    <div class="support-row" v-for="s in sessions" :key="s.slot??'lan'">
     <div><strong>{{ s.slot===null?t("workspaceLan"):t("sessionTab")+" "+(s.slot+1) }}</strong><small>{{ s.profile }}</small></div>
     <div><strong>{{ stageLabel(s.stage) }}</strong><small v-if="s.worker_running">{{ t("supportWorker") }}</small></div>
     <div v-if="s.route||s.rtt_ms!==null||s.decoded_fps!==null||s.transfer_done!==null">
      <small v-if="s.route">{{ t("networkRoute") }}: {{ s.route==="relay"?"TURN":"P2P" }}</small>
      <small v-if="s.rtt_ms!==null">RTT: {{ s.rtt_ms }} ms</small>
      <small v-if="s.decoded_fps!==null">{{ t("decodedFps") }}: {{ s.decoded_fps.toFixed(1) }}</small>
      <small v-if="s.transfer_done!==null">{{ s.transfer_done.toLocaleString() }} / {{ s.transfer_total?.toLocaleString()??"—" }} B</small>
     </div>
    </div>
    <div class="support-row"><div><strong>{{ t("presenceTitle") }}</strong><small>{{ t("presenceRetries") }}: {{ report.registration.retries }}</small></div><div><strong>{{ stageLabel(report.registration.stage) }}</strong><small>{{ t("presenceHeartbeats") }}: {{ report.registration.heartbeats }}</small></div></div>
    <button :disabled="busy" @click="showJson=!showJson">{{ t(showJson?"runtimeHideReport":"runtimeShowReport") }}</button>
    <textarea v-if="showJson" :value="json" readonly rows="10" class="runtime-report" :aria-label="t('runtimeShowReport')" @focus="($event.target as HTMLTextAreaElement).select()"/>
   </template>
  </div>
 </details>
</template>
