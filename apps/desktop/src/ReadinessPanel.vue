<script setup lang="ts">
import {ref,onBeforeUnmount} from "vue";
import {invoke,isTauri} from "@tauri-apps/api/core";
import type {TextKey} from "./i18n";
type Caps={os:string;desktop_session:string;view_candidate:boolean;input_candidate:boolean;sidecar_present:boolean;wayland_portal:boolean};
type Permission="granted"|"required"|"system_managed";
const props=defineProps<{t:(key:TextKey)=>string;blocked:boolean}>();
const emit=defineEmits<{active:[boolean]}>();
const native=isTauri(),running=ref(false),caps=ref<Caps|null>(null),permission=ref<Permission|null>(null),attempted=ref(false);
let disposed=false;
const capability=(value:boolean|undefined):TextKey=>value===undefined?"readinessUnknown":value?"readinessCandidate":"serviceUnsupported";
const permissionKey=(p:Permission|null):TextKey=>p==="granted"?"permissionGranted":p==="required"?"permissionRequired":p==="system_managed"?"permissionSystem":"readinessUnknown";
async function check(){
 if(!native||props.blocked||running.value)return;
 running.value=true;emit("active",true);caps.value=null;permission.value=null;attempted.value=false;
 try{
  const [platform,screen]=await Promise.allSettled([invoke<Caps>("platform_capabilities"),invoke<Permission>("capture_permission")]);
  if(!disposed){caps.value=platform.status==="fulfilled"?platform.value:null;permission.value=screen.status==="fulfilled"?screen.value:null;attempted.value=true;}
 }finally{if(!disposed){running.value=false;emit("active",false);}}
}
onBeforeUnmount(()=>{disposed=true;if(running.value)emit("active",false);});
</script>
<template>
 <section class="panel readiness-panel">
  <header class="preview-head"><h2>{{ t("readinessTitle") }}</h2><button :disabled="!native||blocked||running" @click="check">{{ t(running?"busy":"readinessCheck") }}</button></header>
  <p>{{ t("readinessNotice") }}</p>
  <p v-if="!native" class="muted">{{ t("browser") }}</p>
  <template v-if="attempted">
   <div class="preference-row"><label>{{ t("updatesPlatform") }}</label><span>{{ caps?caps.os+" · "+caps.desktop_session:t("readinessUnknown") }}</span></div>
   <div class="preference-row"><label>{{ t("sidecarTitle") }}</label><span>{{ t(caps?caps.sidecar_present?"runtimeUnverified":"runtimeMissing":"readinessUnknown") }}</span></div>
   <div class="preference-row"><label>{{ t("serviceView") }}</label><span>{{ t(capability(caps?.view_candidate)) }}</span></div>
   <div class="preference-row"><label>{{ t("serviceInput") }}</label><span>{{ t(capability(caps?.input_candidate)) }}</span></div>
   <div class="preference-row"><label>{{ t("permission") }}</label><span>{{ t(permissionKey(permission)) }}</span></div>
   <div v-if="caps?.desktop_session==='wayland'" class="preference-row"><label>{{ t("servicePortal") }}</label><span>{{ t(capability(caps.wayland_portal)) }}</span></div>
   <p class="muted">{{ t("readinessNotAcceptance") }}</p>
  </template>
 </section>
</template>
