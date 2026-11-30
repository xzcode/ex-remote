<script setup lang="ts">
import {computed,ref,watch} from "vue";
import {invoke,isTauri} from "@tauri-apps/api/core";
import type {TextKey} from "./i18n";
type Device={device_id:string;public_key:string;label:string;group_name:string;note:string;favorite:boolean};
type History={device_id:string;mode:string;ended_at:number;outcome:string;duration_sec:number};
type TransferReceipt=History&{direction:"send"|"receive";done:number|null;total:number|null;verified:boolean;checkpoint:number|null};
const props=defineProps<{t:(key:TextKey)=>string;serverId:string;disabled:boolean;online?:boolean;statuses?:{device_id:string;online:boolean;busy:boolean}[];checkedAt?:number|null;section?:"devices"|"history";canReview?:boolean}>();
const emit=defineEmits<{active:[value:boolean];review:[device:{device_id:string;public_key:string}]}>();
const records=ref<Device[]>([]);const label=ref("");const id=ref("");const key=ref("");
const verified=ref(false);const removeId=ref("");const busy=ref(false);const error=ref("");
watch(busy,value=>emit("active",value));
const query=ref(""),group=ref(""),favorites=ref(false),history=ref<History[]>([]),confirmClear=ref(false);
const transferRows=ref<TransferReceipt[]>([]),historyKind=ref<"sessions"|"transfers">("sessions"),transferFilter=ref<"all"|"verified"|"unverified">("all");
const confirmClearTransfer=ref(false),renameId=ref(""),renameDraft=ref("");
const shownTransfers=computed(()=>transferRows.value.filter(r=>transferFilter.value==="all"||r.verified===(transferFilter.value==="verified")));
const names:Record<string,TextKey>={file:"exchangeFile",directory:"exchangeDirectory",catalog:"catalogMode",catalog_batch:"catalogBatchMode",test:"secureTest",view:"screenView",control:"controlMode"};
const outcomes:Record<string,TextKey>={passed:"controlEnded",failed:"lanFailed",canceled:"lanCanceled"};
const nameFor=(id:string)=>records.value.find(d=>d.device_id===id)?.label??id.slice(0,12)+"…";
function modeName(mode:string){return props.t(names[mode]??"sessionProfile");}
function outcomeName(outcome:string){return props.t(outcomes[outcome]??"sessionStatusUnavailable");}
function beginRename(d:Device){renameId.value=d.device_id;renameDraft.value=d.label;}
function cancelRename(){renameId.value="";renameDraft.value="";}
async function rename(d:Device){
 if(!isTauri()||busy.value||props.disabled||renameId.value!==d.device_id||!renameDraft.value.trim())return;
 busy.value=true;error.value="";
 const stamp=revision;
 try{const data=await invoke<Device[]>("trusted_rename",{serverId:props.serverId,deviceId:d.device_id,publicKey:d.public_key,previous:d.label,label:renameDraft.value.trim(),confirmed:true});
 if(stamp===revision){records.value=data;cancelRename();}}
 catch(e){if(stamp===revision)error.value=String(e);}finally{busy.value=false;}
}
const filtered=computed(()=>records.value.filter(d=>(!favorites.value||d.favorite)&&(!group.value||d.group_name===group.value)&&[d.label,d.device_id,d.group_name,d.note].some(s=>s.toLowerCase().includes(query.value.toLowerCase()))));
const groups=computed(()=>[...new Set(records.value.map(d=>d.group_name).filter(Boolean))].sort());
let revision=0,historyRevision=0;
function statusFor(id:string):TextKey{
 const d=props.online&&props.checkedAt&&Date.now()/1000-props.checkedAt<30?props.statuses?.find(d=>d.device_id===id):undefined;
 return !d?"deviceUnknown":!d.online?"presenceOffline":d.busy?"deviceBusy":"presenceOnline";
}
async function refreshStatus(){
 if(!props.online||!filtered.value.length)return;error.value="";
 try{await invoke("presence_lookup",{serverId:props.serverId,deviceIds:filtered.value.slice(0,32).map(d=>d.device_id)});}catch(e){error.value=String(e);}
}
async function loadHistory(){
 const scope=props.serverId,stamp=++historyRevision;
 if(!isTauri())return;
 try{
  const [sessions,transfers]=await Promise.all([invoke<History[]>("connection_history",{serverId:scope}),invoke<TransferReceipt[]>("transfer_history",{serverId:scope})]);
  if(scope===props.serverId&&stamp===historyRevision){history.value=sessions;transferRows.value=transfers;}
 }catch(e){if(scope===props.serverId)error.value=String(e);}
}
async function clearTransferHistory(){
 if(!isTauri()||!confirmClearTransfer.value||busy.value||props.disabled)return;
 busy.value=true;error.value="";historyRevision++;
 const scope=props.serverId;
 try{await invoke("clear_transfer_history",{serverId:scope,confirmed:true});if(scope===props.serverId){transferRows.value=[];confirmClearTransfer.value=false;}}
 catch(e){if(scope===props.serverId)error.value=String(e);}finally{busy.value=false;}
}
async function saveMetadata(d:Device){
 if(busy.value||props.disabled)return;busy.value=true;
 try{records.value=await invoke("trusted_metadata",{serverId:props.serverId,deviceId:d.device_id,groupName:d.group_name,note:d.note,favorite:d.favorite});}catch(e){error.value=String(e);}finally{busy.value=false;}
}
async function clearHistory(){
 if(!confirmClear.value||busy.value||props.disabled)return;busy.value=true;historyRevision++;
 try{await invoke("clear_connection_history",{serverId:props.serverId,confirmed:true});history.value=[];confirmClear.value=false;}catch(e){error.value=String(e);}finally{busy.value=false;}
}
async function load(){
 const stamp=++revision;records.value=[];error.value="";if(!isTauri())return;
 try{const data=await invoke<Device[]>("trusted_list",{serverId:props.serverId});if(stamp===revision)records.value=data;}
 catch(e){if(stamp===revision)error.value=String(e);}
}
watch(()=>props.serverId,()=>{verified.value=false;removeId.value="";cancelRename();confirmClear.value=false;confirmClearTransfer.value=false;void load();history.value=[];transferRows.value=[];if(isTauri())void loadHistory();},{immediate:true});
watch([id,key,label],()=>{verified.value=false;});
async function add(){
 if(busy.value||props.disabled||!verified.value)return;busy.value=true;error.value="";
 try{records.value=await invoke("trusted_add",{serverId:props.serverId,deviceId:id.value.trim(),publicKey:key.value.trim(),label:label.value.trim(),confirmed:verified.value});label.value="";id.value="";key.value="";verified.value=false;}
 catch(e){error.value=String(e);}finally{busy.value=false;}
}
async function remove(){
 if(busy.value||props.disabled||!removeId.value)return;busy.value=true;error.value="";
 try{records.value=await invoke("trusted_remove",{serverId:props.serverId,deviceId:removeId.value,confirmed:true});removeId.value="";}
 catch(e){error.value=String(e);}finally{busy.value=false;}
}
</script>
<template>
<section v-if="section!=='history'" class="panel lan-panel device-panel">
 <h2>{{ t("trustTitle") }}</h2><p class="muted">{{ t("trustDescription") }}</p>
 <div class="device-toolbar"><input v-model="query" :placeholder="t('deviceSearch')" :aria-label="t('deviceSearch')"/><select v-model="group" :aria-label="t('deviceGroup')"><option value="">{{ t("deviceAllGroups") }}</option><option v-for="g in groups" :key="g">{{ g }}</option></select><label class="check-label"><input type="checkbox" v-model="favorites"/>{{ t("deviceFavorites") }}</label><button v-if="online" :disabled="!filtered.length" @click="refreshStatus">{{ t("deviceRefreshStatus") }}</button></div>
 <details v-for="d in filtered" :key="d.device_id" class="device-entry">
  <summary><div class="device-row-icon"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true"><rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8m-4-4v4"/></svg></div><div class="device-row-name"><strong>{{ d.label }}</strong><small>{{ d.group_name||d.device_id.slice(0,12)+"…" }}</small></div><span class="status">{{ t(statusFor(d.device_id)) }}</span></summary>
  <div class="field device-details">
   <label>{{ t("presenceDeviceId") }}</label><input readonly :value="d.device_id" class="key-input"/>
   <label>{{ t("trustPublicKey") }}</label><input readonly :value="d.public_key" class="key-input"/>
   <button v-if="renameId!==d.device_id" :disabled="disabled||busy" @click="beginRename(d)">{{ t("deviceRename") }}</button>
   <div v-else class="actions"><input v-model="renameDraft" maxlength="64" :aria-label="t('trustLabel')" :disabled="disabled||busy"/><button :disabled="disabled||busy||!renameDraft.trim()||renameDraft.trim()===d.label" @click="rename(d)">{{ t("profileSaveEdit") }}</button><button :disabled="busy" @click="cancelRename">{{ t("trustCancel") }}</button></div>
   <label>{{ t("deviceGroup") }}</label><input v-model="d.group_name" maxlength="64" :disabled="disabled||busy"/><label>{{ t("deviceNote") }}</label><input v-model="d.note" maxlength="256" :disabled="disabled||busy"/><label class="check-label"><input type="checkbox" v-model="d.favorite" :disabled="disabled||busy"/>{{ t("deviceFavorites") }}</label>
   <div class="actions"><button v-if="canReview" class="primary" :disabled="disabled||busy" @click="emit('review', {device_id:d.device_id,public_key:d.public_key})">{{ t("workspaceReviewDevice") }}</button><button :disabled="disabled||busy" @click="saveMetadata(d)">{{ t("deviceSaveMetadata") }}</button><button class="danger-text" :disabled="disabled||busy" @click="removeId=d.device_id">{{ t("trustRemove") }}</button></div>
   <div v-if="removeId===d.device_id" class="actions"><button :disabled="disabled||busy" @click="remove">{{ t("trustConfirmRemove") }}</button><button @click="removeId=''">{{ t("trustCancel") }}</button></div>
  </div>
 </details>
 <p v-if="!filtered.length" class="empty-state muted">{{ t(!records.length?"trustEmpty":"workspaceNoMatch") }}</p>
 <details class="connection-section"><summary>{{ t("trustSave") }}</summary>
 <div class="field">
  <label>{{ t("trustLabel") }}</label><input v-model="label" maxlength="64" :disabled="disabled||busy"/>
  <label>{{ t("presenceDeviceId") }}</label><input v-model="id" maxlength="64" class="key-input" :disabled="disabled||busy"/>
  <label>{{ t("trustPublicKey") }}</label><input v-model="key" maxlength="64" class="key-input" :disabled="disabled||busy"/>
  <label class="check-label"><input type="checkbox" v-model="verified" :disabled="disabled||busy"/>{{ t("trustConsent") }}</label>
  <button class="primary" :disabled="disabled||busy||!verified||!label.trim()||id.trim().length!==64||key.trim().length!==64" @click="add">{{ t("trustSave") }}</button>
 </div></details>
 <p v-if="error" class="error" role="alert">{{ error }}</p>
</section>
<section v-if="section!=='devices'" class="panel lan-panel history-panel">
 <div class="preview-head"><h2>{{ t("deviceHistory") }}</h2><button :disabled="busy" @click="loadHistory">{{ t("refresh") }}</button></div>
 <div class="actions history-tabs" role="group" :aria-label="t('deviceHistory')"><button :aria-pressed="historyKind==='sessions'" :class="{primary:historyKind==='sessions'}" @click="historyKind='sessions'">{{ t("historySessions") }}</button><button :aria-pressed="historyKind==='transfers'" :class="{primary:historyKind==='transfers'}" @click="historyKind='transfers'">{{ t("historyTransfers") }}</button></div>
 <template v-if="historyKind==='sessions'">
  <div v-if="history.length" class="history-list"><div v-for="(h,i) in history" :key="i" class="history-row"><div><strong>{{ nameFor(h.device_id) }}</strong><small>{{ new Date(h.ended_at*1000).toLocaleString() }}</small></div><span>{{ modeName(h.mode) }}</span><span>{{ outcomeName(h.outcome) }}</span><span>{{ h.duration_sec }}s</span></div></div>
  <p v-else class="empty-state muted">{{ t("workspaceHistoryEmpty") }}</p>
  <div class="field"><label class="check-label"><input type="checkbox" v-model="confirmClear" :disabled="disabled||busy"/>{{ t("deviceClearHistory") }}</label><button :disabled="disabled||busy||!confirmClear" @click="clearHistory">{{ t("clear") }}</button></div>
 </template>
 <template v-else>
  <p class="muted">{{ t("transferReceiptNotice") }}</p>
  <select v-model="transferFilter" :aria-label="t('historyTransfers')"><option value="all">{{ t("historyAll") }}</option><option value="verified">{{ t("transferComplete") }}</option><option value="unverified">{{ t("historyUnverified") }}</option></select>
  <div v-if="shownTransfers.length" class="history-list"><div v-for="(h,i) in shownTransfers" :key="i" class="receipt-row">
   <div><strong>{{ nameFor(h.device_id) }}</strong><small>{{ new Date(h.ended_at*1000).toLocaleString() }} · {{ h.duration_sec }}s</small></div>
   <div><strong>{{ modeName(h.mode) }} · {{ t(h.direction==="send"?"transferSent":"transferReceived") }}</strong><small>{{ h.done===null?"—":h.done.toLocaleString() }} / {{ h.total===null?"—":h.total.toLocaleString() }} B</small></div>
   <div><strong>{{ outcomeName(h.outcome) }}</strong><small :class="h.verified?'muted':'error'">{{ t(h.verified?"transferComplete":"historyUnverified") }}</small><small v-if="h.checkpoint!==null">{{ t("resumeSaved") }}: {{ h.checkpoint.toLocaleString() }} B</small></div>
  </div></div>
  <p v-else class="empty-state muted">{{ t("historyTransfersEmpty") }}</p>
  <div class="field"><label class="check-label"><input type="checkbox" v-model="confirmClearTransfer" :disabled="disabled||busy"/>{{ t("transferClearConfirm") }}</label><button :disabled="disabled||busy||!confirmClearTransfer" @click="clearTransferHistory">{{ t("clear") }}</button></div>
 </template>
 <p v-if="error" class="error" role="alert">{{ error }}</p>
</section>
</template>
