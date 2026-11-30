<script setup lang="ts">
import {computed,onMounted,onBeforeUnmount,ref,watch} from "vue";
import {invoke,isTauri} from "@tauri-apps/api/core";
import type {TextKey} from "./i18n";
type Profile={label:string;url:string;server_id:string};
type ImportRow={profile:Profile;status:"new"|"existing"|"conflict"};
const props=defineProps<{t:(key:TextKey)=>string;blocked:boolean}>();
const emit=defineEmits<{active:[value:boolean]}>();
const native=isTauri(),rows=ref<Profile[]>([]),query=ref(""),busy=ref(false),error=ref(""),notice=ref<TextKey|null>(null),count=ref<number|null>(null);
const preview=ref<ImportRow[]|null>(null),selected=ref<string[]>([]),confirmed=ref(false);
let disposed=false;
const filtered=computed(()=>rows.value.filter(p=>[p.label,p.url,p.server_id].some(v=>v.toLowerCase().includes(query.value.trim().toLowerCase()))));
const newRows=computed(()=>preview.value?.filter(r=>r.status==="new")??[]);
const chosen=computed(()=>newRows.value.filter(r=>selected.value.includes(r.profile.server_id)).map(r=>r.profile));
const locked=computed(()=>!native||props.blocked||busy.value);
const canImport=computed(()=>!locked.value&&confirmed.value&&chosen.value.length>0&&rows.value.length+chosen.value.length<=64);
const statuses:Record<ImportRow["status"],TextKey>={new:"libraryNew",existing:"libraryExisting",conflict:"libraryConflict"};
watch(selected,()=>{confirmed.value=false;});
function clearPreview(){preview.value=null;selected.value=[];confirmed.value=false;}
function status(key:TextKey,n:number|null=null){notice.value=key;count.value=n;}
async function task(work:()=>Promise<void>){
 if(locked.value)return;
 busy.value=true;emit("active",true);error.value="";notice.value=null;count.value=null;
 try{await work();}catch(e){if(!disposed)error.value=String(e);}
 finally{if(!disposed){busy.value=false;emit("active",false);}}
}
function refresh(){return task(async()=>{const data=await invoke<Profile[]>("server_profiles_list");if(!disposed){rows.value=data;clearPreview();}});}
function exportProfiles(){return task(async()=>{
 if(!rows.value.length)return;
 const n=await invoke<number|null>("server_profile_export",{confirmed:true});
 if(!disposed)status(n===null?"libraryCanceled":"libraryExported",n);
});}
function inspect(){return task(async()=>{
 clearPreview();
 const data=await invoke<ImportRow[]|null>("server_profile_import_preview",{confirmed:true});
 if(disposed)return;
 if(data===null){status("libraryCanceled");return;}
 // Preview is read-only, and every candidate starts unselected.
 preview.value=data;
});}
function selectAll(){
 if(locked.value)return;
 // Do not silently truncate a selection when the database is at capacity.
 selected.value=newRows.value.map(r=>r.profile.server_id);
}
function applyImport(){
 if(!canImport.value)return;
 const profiles=chosen.value.map(p=>({...p}));
 return task(async()=>{
  const data=await invoke<Profile[]>("server_profile_import_apply",{profiles,confirmed:true});
  if(!disposed){rows.value=data;clearPreview();status("libraryImported",profiles.length);}
 });
}
onMounted(()=>void refresh());
onBeforeUnmount(()=>{disposed=true;if(busy.value)emit("active",false);});
</script>
<template>
 <section class="panel profile-library">
  <header class="preview-head"><h2>{{ t("libraryTitle") }}</h2><button :disabled="locked" @click="refresh">{{ t("refresh") }}</button></header>
  <p>{{ t("libraryNotice") }}</p>
  <div class="actions"><button :disabled="locked||!rows.length" @click="exportProfiles">{{ t("libraryExport") }}</button><button :disabled="locked" @click="inspect">{{ t("libraryImport") }}</button></div>
  <p v-if="!native" class="muted">{{ t("browser") }}</p>
  <p v-if="notice" role="status">{{ t(notice) }}<span v-if="count!==null"> · {{ count }}</span></p>
  <p v-if="error" class="error" role="alert">{{ error }}</p>
  <div v-if="preview" class="library-preview">
   <header class="preview-head"><h3>{{ t("libraryReview") }}</h3><button :disabled="locked" @click="clearPreview">{{ t("trustCancel") }}</button></header>
   <p class="muted">{{ t("libraryReviewNotice") }}</p>
   <div class="actions"><button :disabled="locked||!newRows.length" @click="selectAll">{{ t("librarySelectNew") }}</button><button :disabled="locked||!selected.length" @click="selected=[]">{{ t("checkpointClear") }}</button></div>
   <div v-for="row in preview" :key="row.profile.server_id" class="library-row" :data-status="row.status">
    <input type="checkbox" v-model="selected" :value="row.profile.server_id" :disabled="locked||row.status!=='new'" :aria-label="row.profile.label"/>
    <div><strong>{{ row.profile.label }}</strong><small>{{ row.profile.url }}</small><code>{{ row.profile.server_id }}</code></div>
    <span class="library-state">{{ t(statuses[row.status]) }}</span>
   </div>
   <p v-if="rows.length+chosen.length>64" class="error">{{ t("libraryCapacity") }}</p>
   <label class="check-label"><input type="checkbox" v-model="confirmed" :disabled="locked||!chosen.length"/>{{ t("libraryConfirm") }}</label>
   <button class="primary" :disabled="!canImport" @click="applyImport">{{ t("libraryApply") }} ({{ chosen.length }})</button>
  </div>
  <div class="field">
   <label>{{ t("serverProfilesTitle") }} ({{ filtered.length }}/{{ rows.length }})</label>
   <div class="actions"><input v-model="query" maxlength="128" :placeholder="t('librarySearch')" :aria-label="t('librarySearch')"/><button :disabled="!query" @click="query=''">{{ t("catalogClearSearch") }}</button></div>
   <div v-for="p in filtered" :key="p.server_id" class="library-saved"><strong>{{ p.label }}</strong><small>{{ p.url }}</small><code>{{ p.server_id }}</code></div>
   <p v-if="!filtered.length" class="muted">{{ t(rows.length?"workspaceNoMatch":"libraryEmpty") }}</p>
  </div>
 </section>
</template>
