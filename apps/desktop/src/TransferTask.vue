<script setup lang="ts">
import {computed,ref,watch} from "vue";
import type {TextKey} from "./i18n";
import {sampleTransfer,transferProgress,transferEta,type TransferSnapshot,type TransferSample,type TransferPhase} from "./transfer-progress";
const props=defineProps<{t:(key:TextKey)=>string;snapshot:TransferSnapshot;title:TextKey;busy:boolean;stale:boolean;canPause:boolean;canStop:boolean}>();
const emit=defineEmits<{pause:[];stop:[]}>();
const sample=ref<TransferSample|null>(null);
watch([()=>props.snapshot,()=>props.busy,()=>props.stale],([s,busy,stale])=>{sample.value=busy||stale?null:sampleTransfer(sample.value,s,performance.now());},{immediate:true});
const progress=computed(()=>transferProgress(props.snapshot));
const phases:Record<TransferPhase,TextKey>={waiting:"transferWaiting",moving:"transferMoving",paused:"exchangePaused",verifying:"transferVerifying",verified:"transferComplete",failed:"transferFailed",canceled:"lanCanceled",ended:"transferUnconfirmed",stopping:"controlStopping"};
const eta=computed(()=>transferEta(props.snapshot,sample.value));
function bytes(n:number|null){if(n===null)return "—";const units=["B","KiB","MiB","GiB"];let unit=0;while(n>=1024&&unit<units.length-1){n/=1024;unit++;}return n.toLocaleString(undefined,{maximumFractionDigits:unit?1:0})+" "+units[unit];}
function duration(seconds:number|null){if(seconds===null)return "—";const m=Math.floor(seconds/60),s=seconds%60;return m?m+" min "+s+" s":s+" s";}
</script>
<template>
 <section class="transfer-task" :data-phase="progress.phase" :aria-label="t('exchangeProgress')">
  <header><div><strong>{{ t(title) }}</strong><small>{{ t(snapshot.stage==='stopping'?'controlStopping':phases[progress.phase]) }}</small></div><strong v-if="progress.percent!==null" class="transfer-percent">{{ progress.percent }}%</strong></header>
  <progress v-if="progress.percent!==null" :aria-label="t('exchangeProgress')" max="100" :value="progress.percent"/>
  <div class="transfer-metrics">
   <div><span>{{ t("transferBytes") }}</span><strong>{{ bytes(progress.done) }} / {{ bytes(progress.total) }}</strong></div>
   <div><span>{{ t("transferSpeed") }}</span><strong>{{ sample?.rate==null?"—":bytes(sample.rate)+"/s" }}</strong></div>
   <div><span>{{ t("transferEta") }}</span><strong>{{ duration(eta) }}</strong></div>
  </div>
  <p v-if="stale" class="muted">{{ t("transferStale") }}</p>
  <p v-if="snapshot.resume_offset!=null&&snapshot.resume_offset>0" class="muted">{{ t("resumeOffset") }}: {{ bytes(snapshot.resume_offset) }}</p>
  <p v-if="snapshot.checkpoint_saved!=null&&snapshot.checkpoint_saved>0" class="muted">{{ t("resumeSaved") }}: {{ bytes(snapshot.checkpoint_saved) }}</p>
  <p v-if="snapshot.transfer_verified" class="muted">{{ t("exchangeVerified") }}</p>
  <div v-if="canPause||canStop" class="actions"><button v-if="canPause" :disabled="busy" @click="emit('pause')">{{ t(snapshot.transfer_paused?"exchangeResume":"exchangePause") }}</button><button v-if="canStop" :disabled="busy" @click="emit('stop')">{{ t("lanDisconnect") }}</button></div>
 </section>
</template>
