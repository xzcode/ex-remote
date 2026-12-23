<script setup lang="ts">
import {computed,ref,watch,onMounted,onBeforeUnmount,nextTick} from "vue";
import {invoke,isTauri} from "@tauri-apps/api/core";
import type {TextKey} from "./i18n";
import {getCurrentWebview} from "@tauri-apps/api/webview";
import ServerProfiles from "./ServerProfiles.vue";
import ServerPreflight from "./ServerPreflight.vue";
import FileCatalog from "./FileCatalog.vue";
import WorkspaceIcon from "./WorkspaceIcon.vue";
import {selectedRows} from "./catalog-view";
import TransferTask from "./TransferTask.vue";
import {transferProgress} from "./transfer-progress";
import {formatDeviceCode,normalizeDeviceCode,validDeviceCode} from "./device-code";
import {captureRetryDraft,retryDeviceCode,type RetryDraft} from "./retry-draft";
import officialService from "../../../crates/rendezvous-client/official-service.json";
type SlotSummary={status:TextKey;mode:TextKey;active:boolean;percent:number|null};
type Stage="idle"|"starting"|"awaiting_approval"|"connecting"|"listening"|"connected"|"stopping"|"passed"|"failed"|"canceled";
type CatalogEntry={parts:string[];directory:boolean;size:number};
type Change={op:'create_folder';parent:number|null;name:string}|{op:'create_file';parent:number|null;name:string}|{op:'rename';index:number;name:string}|{op:'recycle';index:number}|{op:'restore';index:number;parent:number|null;name:string};
type FileReview={items:{operation:string;source:string[]|null;destination:string[];subtree_entries?:number|null;subtree_bytes?:number|null}[];recovery:string|null};
type PowerAction="shutdown"|"restart";
type PowerReview={action:PowerAction;token:string};
type Snapshot={privacy_available?:boolean;privacy_paused?:boolean;privacy_pending?:boolean|null;power_review?:PowerReview|null;power_approved?:boolean;power_accepted?:PowerAction|null;power_os_submitted?:boolean;stage:Stage;active:boolean;local_key:string|null;device_id:string|null;detail:string|null;profile:string;input_released:boolean;decoded_fps?:number|null;decoded_bps?:number|null;transfer_done?:number|null;transfer_total?:number|null;transfer_verified?:boolean;transfer_paused?:boolean;checkpoint_saved?:number|null;directory_entries?:number|null;clipboard_sent?:number|null;clipboard_received?:number|null;catalog?:CatalogEntry[];catalog_ready?:boolean;catalog_selected?:number|null;manage_review?:FileReview|null;manage_token?:string|null;manage_submitted?:boolean;manage_approved?:boolean;manage_applied?:number|null;armed?:boolean;service_running?:boolean;service_completed?:number;extended?:boolean;stream_quality?:string|null;stream_decoded?:string|null;resume_offset?:number|null;audio_volume?:number|null;network_bps?:number|null;rtt_ms?:number|null;loss_pct?:number|null;route_type?:string|null};
type Device={device_id:string;public_key:string;label:string};
type Display={id:number;name:string;width:number;height:number;primary:boolean};
const props=defineProps<{t:(key:TextKey)=>string;slot:number;visible:boolean;initialMode?:"view"|"control"|"file";initialCode?:string;initialRole?:"host"|"controller";initialInvitation?:string;initialPeer?:{url:string;server_id:string;device_id:string;public_key:string}|null}>();
const emit=defineEmits<{active:[value:boolean];summary:[value:SlotSummary]}>();
const native=isTauri(),role=ref<"host"|"controller">(props.initialRole??"controller"),mode=ref<"test"|"view"|"control"|"file"|"text"|"png"|"audio"|"directory"|"clipboard_sync"|"catalog"|"catalog_batch"|"av_view"|"av_control"|"manage"|"power">(props.initialMode??"view");
type PlatformCaps={os:string;desktop_session:string;portal_sources:string[];portal_version:number|null;portal_detail:string|null;wayland_portal:boolean;portal_control:boolean};
const platform=ref<PlatformCaps|null>(null),portalSource=ref("");
const powerAction=ref<PowerAction>("restart"),powerConfirmed=ref(false);
const powerLabel=(a:PowerAction):TextKey=>a==="shutdown"?"powerShutdown":"powerRestart";
const isWayland=computed(()=>platform.value?.desktop_session==="wayland");
const portalHost=computed(()=>isWayland.value&&role.value==="host"&&(mode.value==="view"||mode.value==="control"));
const sender=ref<"host"|"controller">("controller"),transferPath=ref(""),volume=ref(75);
const extraDisplays=ref<number[]>([]),secondaryControl=ref(false);
const canSecondary=computed(()=>platform.value?.os!=="linux"&&role.value==="host"&&(mode.value==="control"||mode.value==="av_control"));
const catalogQuery=ref(""),catalogChoice=ref<number|null>(null),batchChoice=ref<number[]>([]);
const fileModes=[{value:"file",label:"exchangeFile"},{value:"directory",label:"exchangeDirectory"},{value:"catalog",label:"catalogMode"},{value:"catalog_batch",label:"catalogBatchMode"},{value:"manage",label:"manageMode"}] as const;
const selectedCatalog=computed(()=>selectedRows(snapshot.value.catalog??[],mode.value==="catalog_batch"?batchChoice.value:catalogChoice.value===null?[]:[catalogChoice.value]));
function chooseCatalog(indexes:number[]){
 if(busy.value||pollUnavailable.value||!snapshot.value.active||snapshot.value.stage!=="connected"||snapshot.value.catalog_selected!=null)return;
 if(mode.value==="catalog_batch")batchChoice.value=indexes;
 else if(mode.value==="catalog")catalogChoice.value=indexes[0]??null;
}
const changes=ref<Change[]>([]),operation=ref<"create_folder"|"create_file"|"rename"|"recycle"|"restore">("create_folder"),newName=ref(""),parentIndex=ref<number|null>(null),fileIndex=ref<number|null>(null),reviewConfirmed=ref(false),planConfirmed=ref(false);
const managedEditable=computed(()=>mode.value==="manage"&&role.value==="controller"&&snapshot.value.catalog_ready&&snapshot.value.stage==="connected"&&!snapshot.value.manage_submitted);
const manageFile=computed(()=>operation.value==="rename"||operation.value==="recycle"||operation.value==="restore");
const actionNames:Record<string,TextKey>={create_folder:"manageCreateFolder",create_file:"manageCreateFile",rename:"manageRename",recycle:"manageRecycle",restore:"manageRestore"};
const recoveryRoot=(parts:string[])=>parts.some(s=>s.toLowerCase().startsWith("remote-ex-recovery-"));
const recoverable=(parts:string[])=>parts.length===2&&/^Remote-EX-Recovery-[0-9a-f]{32}$/.test(parts[0]);
watch(operation,()=>{fileIndex.value=null;parentIndex.value=null;newName.value="";});
const actionName=(op:string):TextKey=>actionNames[op]??"manageUnknown";
function appendChange(){
 if(!managedEditable.value||changes.value.length>=4)return;
 if(manageFile.value){if(fileIndex.value===null)return;changes.value.push(operation.value==="restore"?{op:"restore",index:fileIndex.value,parent:parentIndex.value,name:newName.value.trim()}:operation.value==="rename"?{op:"rename",index:fileIndex.value,name:newName.value.trim()}:{op:"recycle",index:fileIndex.value});}
 else if(operation.value==="create_folder"){changes.value.push({op:"create_folder",parent:parentIndex.value,name:newName.value.trim()});}
 else if(operation.value==="create_file"){changes.value.push({op:"create_file",parent:parentIndex.value,name:newName.value.trim()});}
 newName.value="";planConfirmed.value=false;
}
function describeChange(c:Change){const row=snapshot.value.catalog??[];if(c.op==="restore"){const src=row[c.index]?.parts.join("/")??"?";return `${src} → ${c.parent===null?"":(row[c.parent]?.parts.join("/")??"?")+"/"}${c.name}`;}if(c.op==="rename"||c.op==="recycle"){const src=row[c.index]?.parts.join("/")??"?";return c.op==="rename"?`${src} → ${c.name}`:src;}return `${c.parent===null?"":(row[c.parent]?.parts.join("/")??"?")+"/"}${c.name}`;}

const catalogRows=computed(()=> (snapshot.value.catalog??[]).map((entry,index)=>({entry,index})).filter(({entry})=>entry.parts.join("/").toLowerCase().includes(catalogQuery.value.toLowerCase())));
const resumeFrom=ref(""),checkpointPath=ref("");
const checkpointReport=ref<{name:string;total:number;offset:number}|null>(null),checkpointError=ref(false);
let checkpointRevision=0;
watch(resumeFrom,()=>{checkpointRevision++;checkpointReport.value=null;checkpointError.value=false;});

const fileReceiver=computed(()=>mode.value==="file"&&role.value!==sender.value);
watch([mode,role,sender],()=>{transferPath.value="";resumeFrom.value="";checkpointPath.value="";saveHistory.value=false;});
const isExchange=computed(()=>["file","text","png","directory"].includes(mode.value));
const isView=computed(()=>mode.value==="view"||mode.value==="av_view");
const isAv=computed(()=>mode.value==="av_view"||mode.value==="av_control");
const isDisplay=computed(()=>isView.value||mode.value==="control"||mode.value==="av_control");
const hasAudio=computed(()=>isAv.value||mode.value==="audio");
const official=ref(props.initialMode!=="file"&&!props.initialPeer&&!props.initialInvitation),url=ref(official.value?officialService.url:""),serverId=ref(official.value?officialService.server_id:""),ca=ref(""),relay=ref(false),persistent=ref(official.value&&role.value==="host"),sharedIdentity=ref(false);
const shareAvailable=computed(()=>persistent.value&&role.value==="controller"&&["test","view","control","av_view","av_control"].includes(mode.value));
const enrollment=ref<{device_id:string;public_key:string}|null>(null);
watch(persistent,value=>{if(!value){enrollment.value=null;sharedIdentity.value=false;}});
watch(shareAvailable,value=>{if(!value)sharedIdentity.value=false;});
watch(sharedIdentity,()=>{enrollment.value=null;});
const displays=ref<Display[]>([]),displayId=ref<number|null>(null),trusted=ref<Device[]>([]),chosen=ref(""),peerId=ref(""),peerKey=ref("");
const approved=ref(false),submitted=ref(false),busy=ref(false),error=ref("");
const passwordMode=ref(official.value),connectionPassword=ref(""),connectionCode=ref(formatDeviceCode(props.initialCode??"")),passwordConfirmed=ref(false),showPassword=ref(false);
const passwordInput=ref<HTMLInputElement|null>(null);
const credentialAction=ref<"temporary"|"save"|"reuse">("temporary"),repeatPassword=ref(true);
const reusePassword=computed(()=>role.value==="host"&&credentialAction.value==="reuse");
const validPasswordSetup=computed(()=>reusePassword.value||validPassword.value);
watch(credentialAction,()=>clearPassword());
const passwordEligible=computed(()=>["view","control"].includes(mode.value)&&!portalHost.value);
const validPassword=computed(()=>{const n=new TextEncoder().encode(connectionPassword.value).length;return n>=12&&n<=256&&!/[\x00-\x1f\x7f-\x9f]/.test(connectionPassword.value);});
const validCode=computed(()=>validDeviceCode(connectionCode.value));
function clearPassword(){connectionPassword.value="";passwordConfirmed.value=false;showPassword.value=false;}
function randomPassword(){const a=crypto.getRandomValues(new Uint8Array(12));connectionPassword.value=Array.from(a,x=>x.toString(16).padStart(2,"0")).join("");a.fill(0);showPassword.value=true;passwordConfirmed.value=false;}
watch([role,url,serverId],()=>{clearPassword();connectionCode.value="";credentialAction.value="temporary";});
// Changing view/control scope keeps the same device hint but requires a new
// password and confirmation. No previous authorization is carried over.
watch(mode,()=>{clearPassword();credentialAction.value="temporary";});
watch(passwordMode,v=>{clearPassword();connectionCode.value="";if(v){armed.value=false;secondaryControl.value=false;sharedIdentity.value=false;extraDisplays.value=[];}});
function useCustom(clear=true){
 official.value=false;passwordMode.value=false;
 if(clear){url.value="";serverId.value="";ca.value="";}
}
function useOfficial(){
 if(busy.value||snapshot.value.active)return;
 if(!["view","control"].includes(mode.value))mode.value="view";
 if(portalHost.value){error.value=props.t("officialUnsupported");return;}
 official.value=true;url.value=officialService.url;serverId.value=officialService.server_id;ca.value="";
 passwordMode.value=true;relay.value=false;extended.value=false;
 persistent.value=role.value==="host"&&props.slot===0;
 if(role.value==="host")void nextTick(randomPassword);
}
watch(passwordEligible,v=>{if(!v){if(official.value)useCustom();else passwordMode.value=false;}});
watch(role,v=>{if(official.value){persistent.value=v==="host"&&props.slot===0;void nextTick(()=>{if(v==="host"&&official.value)randomPassword();});}});
const saveHistory=ref(false),invitation=ref(""),quality=ref("compat"),extended=ref(false),armed=ref(false);
const armAvailable=computed(()=>platform.value?.os!=="linux"&&role.value==="host"&&persistent.value&&(mode.value==="view"||mode.value==="control"));
type Invitation={url:string;server_id:string;device_id:string;public_key:string;mode:"test"|"view"|"control"|"av_view"|"av_control";expires_at:number};
const snapshot=ref<Snapshot>({stage:"idle",active:false,local_key:null,device_id:null,detail:null,profile:"routed_test",input_released:false});
watch(()=>snapshot.value.manage_token,()=>{reviewConfirmed.value=false;});
watch(()=>snapshot.value.power_review?.token,()=>{powerConfirmed.value=false;});
const pollUnavailable=ref(native);
let timer:number|undefined,disposed=false,polling=false,revision=0,pollStartedAt=0;
const statuses:Record<Stage,TextKey>={idle:"lanIdle",starting:"lanStarting",awaiting_approval:"lanAwaiting",connecting:"lanConnecting",listening:"lanListening",connected:"routedConnected",stopping:"controlStopping",passed:"sessionEnded",failed:"sessionFailed",canceled:"lanCanceled"};
const statusKey=computed<TextKey>(()=>snapshot.value.armed&&snapshot.value.stage==="listening"?"armedWaiting":statuses[snapshot.value.stage]);
const status=computed(()=>props.t(pollUnavailable.value?"sessionStatusUnavailable":statusKey.value));
const canClearFinished=computed(()=>native&&!busy.value&&!pollUnavailable.value&&!snapshot.value.active&&["passed","failed","canceled"].includes(snapshot.value.stage));
const lastAttempt=ref<RetryDraft|null>(null),offline=ref(!navigator.onLine);
const currentDraft=():RetryDraft=>({code:normalizeDeviceCode(connectionCode.value),url:url.value.trim(),serverId:serverId.value.trim(),caPath:ca.value.trim(),role:role.value,mode:mode.value,passwordMode:passwordMode.value,official:official.value,relay:relay.value,quality:quality.value,extended:extended.value,persistent:persistent.value});
const retryCode=computed(()=>canClearFinished.value?retryDeviceCode(lastAttempt.value,currentDraft()):null);
function networkChanged(){offline.value=!navigator.onLine;if(!offline.value)void poll();}
function windowFocused(){void poll();}

const modeLabels:Record<string,TextKey>={test:"secureTest",view:"screenView",control:"controlMode",av_view:"avView",av_control:"avControl",file:"exchangeFile",directory:"exchangeDirectory",catalog:"catalogMode",catalog_batch:"catalogBatchMode",manage:"manageMode",power:"powerMode",text:"exchangeText",png:"exchangeImage",clipboard_sync:"clipboardSync",audio:"audioMode"};
const observedMode=computed(()=>snapshot.value.profile.replace(/^routed_/,"").replace(/_(host|controller)$/,""));
const transferMode=computed(()=>["file","directory","catalog","catalog_batch","text","png"].includes(observedMode.value)&&snapshot.value.stage!=="idle");
const transferLabel=computed<TextKey>(()=>modeLabels[observedMode.value]??"exchangeProgress");
const canPauseTransfer=computed(()=>!pollUnavailable.value&&observedMode.value==="file"&&mode.value==="file"&&snapshot.value.active&&snapshot.value.stage==="connected"&&!snapshot.value.transfer_verified&&role.value===sender.value);
const canStopTransfer=computed(()=>snapshot.value.active&&snapshot.value.stage!=="stopping");
watch([snapshot,mode,busy,pollUnavailable],()=>emit("summary",{status:pollUnavailable.value?"sessionStatusUnavailable":busy.value&&snapshot.value.stage==="idle"?"sessionWorking":statusKey.value,mode:modeLabels[snapshot.value.stage==="idle"?mode.value:observedMode.value]??"sessionProfile",active:snapshot.value.active,percent:transferMode.value&&!pollUnavailable.value?transferProgress(snapshot.value).percent:null}),{immediate:true});
const validHex=(s:string)=>/^[a-fA-F0-9]{64}$/.test(s.trim());
// These are local input checks, not evidence of reachability or trust. Keep the
// same checks in the start gate and checklist; native code verifies the server.
const validServerUrl=computed(()=>{
 const value=url.value.trim();
 if(!value.startsWith("wss://")||/[\s\\?#]/.test(value))return false;
 try{const endpoint=new URL(value);return !!endpoint.hostname&&endpoint.pathname==="/v1/ws"&&!endpoint.username&&!endpoint.password;}
 catch{return false;}
});
const validServerId=computed(()=>validHex(serverId.value)&&!/^0{64}$/.test(serverId.value.trim()));
const officialConfigurationReady=computed(()=>!official.value||passwordMode.value&&url.value===officialService.url&&serverId.value===officialService.server_id&&!ca.value);
const canPrepare=computed(()=> officialConfigurationReady.value&&(!passwordMode.value||passwordEligible.value&&validPasswordSetup.value&&passwordConfirmed.value&&(role.value==="host"?(persistent.value&&props.slot===0):validCode.value))&&native&&!busy.value&&!pollUnavailable.value&&snapshot.value.stage==="idle"&&!snapshot.value.active&&validServerUrl.value&&validServerId.value&&(!isWayland.value||mode.value==="view"||mode.value==="test"||mode.value==="power"||mode.value==="control"&&(role.value==="controller"||!!platform.value?.portal_control))&&(!isDisplay.value||role.value==="controller"||(portalHost.value?!!platform.value?.wayland_portal&&!!platform.value.portal_sources.includes(portalSource.value)&&(mode.value!=="control"||portalSource.value==="monitor"&&platform.value.portal_control):displayId.value!==null))&&(!(["file","directory","catalog","catalog_batch"].includes(mode.value)||mode.value==="manage"&&role.value==="host")||!!transferPath.value.trim()));
const canConfirm=computed(()=>!passwordMode.value&&!busy.value&&!pollUnavailable.value&&snapshot.value.stage==="awaiting_approval"&&!!snapshot.value.device_id&&validHex(peerId.value)&&validHex(peerKey.value)&&approved.value&&!submitted.value&&(!snapshot.value.armed||!!chosen.value&&trusted.value.some(d=>d.device_id===chosen.value&&d.public_key===peerKey.value))&&peerKey.value.trim().toLowerCase()!==snapshot.value.local_key);
const passwordChecklist=computed(()=>{
 const items:{label:TextKey;ready:boolean}[]=[];
 if(!official.value){
  items.push({label:"connectionServerUrlReady",ready:validServerUrl.value});
  items.push({label:"connectionServerIdReady",ready:validServerId.value});
 }else if(!officialConfigurationReady.value)items.push({label:"officialNodeDefault",ready:false});
 if(role.value==="controller")items.push({label:"connectionCodeReady",ready:validCode.value});
 if(!reusePassword.value)items.push({label:"connectionPasswordReady",ready:validPassword.value});
 if(role.value==="host"){
  if(props.slot!==0)items.push({label:"connectionHostSlot",ready:false});
  items.push({label:"connectionScreenReady",ready:displayId.value!==null&&passwordEligible.value});
  items.push({label:"connectionIdentityReady",ready:persistent.value});
 }
 items.push({label:"connectionConsentReady",ready:passwordConfirmed.value});
 return items;
});
watch(armAvailable,v=>{if(!v)armed.value=false;});
watch([role,mode],()=>{portalSource.value="";armed.value=false;extended.value=false;secondaryControl.value=false;displayId.value=null;extraDisplays.value=[];displays.value=[];approved.value=false;});
watch(displayId,()=>{extraDisplays.value=[];passwordConfirmed.value=false;});
watch([relay,extended,quality,connectionCode,connectionPassword,persistent,repeatPassword,ca],()=>{passwordConfirmed.value=false;});
watch(()=>snapshot.value.active,active=>{if(!active)clearPassword();});
watch([url,serverId,ca],()=>{trusted.value=[];chosen.value="";peerId.value="";peerKey.value="";approved.value=false;});
watch(chosen,id=>{if(id){peerId.value=id;peerKey.value=trusted.value.find(x=>x.device_id===id)?.public_key??"";}approved.value=false;});
watch([peerId,peerKey],()=>{approved.value=false;});
watch(()=>snapshot.value.stage,s=>{if(s!=="awaiting_approval"){approved.value=false;submitted.value=false;}});
watch(()=>busy.value||snapshot.value.active||pollUnavailable.value,v=>emit("active",v),{immediate:true});
async function poll(){
 if(!native||disposed||busy.value)return;
 if(polling){if(performance.now()-pollStartedAt>3000)pollUnavailable.value=true;return;}
 polling=true;pollStartedAt=performance.now();const stamp=revision;
 try{const s=await invoke<Snapshot>("routed_status",{slot:props.slot});if(!disposed&&revision===stamp){if(s.profile.startsWith("routed_")||s.stage==="idle")snapshot.value=s;pollUnavailable.value=false;}}
 catch{if(!disposed&&revision===stamp)pollUnavailable.value=true;}finally{polling=false;}
}
async function command(name:string,args:Record<string,unknown>={}){
 if(!native||busy.value||pollUnavailable.value&&name!=="routed_disconnect")return;busy.value=true;revision++;error.value="";
 try{snapshot.value=await invoke<Snapshot>(name,{...args,slot:props.slot});pollUnavailable.value=false;}
 catch(e){error.value=String(e);submitted.value=false;}finally{busy.value=false;}
}
async function prepareSlotIdentity(){
 if(!native||busy.value||snapshot.value.active||!persistent.value)return;
 busy.value=true;error.value="";
 try{enrollment.value=await invoke("routed_identity_info",{slot:props.slot,confirmed:true,sharedIdentity:shareAvailable.value&&sharedIdentity.value});}
 catch(e){error.value=String(e);}finally{busy.value=false;}
}
async function chooseTransferFile(){
 if(!native||busy.value||snapshot.value.active||!["file","directory","catalog","catalog_batch","manage"].includes(mode.value))return;
 busy.value=true;error.value="";
 try{const p=await invoke<string|null>("select_transfer_file",{receive:mode.value==="manage"?false:(mode.value==="catalog"||mode.value==="catalog_batch")?role.value==="controller":role.value!==sender.value,directory:mode.value==="manage"?true:(mode.value==="catalog"||mode.value==="catalog_batch")?role.value==="host":mode.value==="directory"&&role.value===sender.value});if(p)transferPath.value=p;}
 catch(e){error.value=String(e);}finally{busy.value=false;}
}
async function chooseCheckpoint(save:boolean){
 if(!native||busy.value||snapshot.value.active||!fileReceiver.value)return;
 busy.value=true;error.value="";
 try{const p=await invoke<string|null>("select_transfer_file",{receive:save});if(p){if(save)checkpointPath.value=p;else resumeFrom.value=p;}}
 catch(e){error.value=String(e);}finally{busy.value=false;}
}
async function inspectCheckpoint(){
 if(!native||busy.value||snapshot.value.active||!fileReceiver.value||!resumeFrom.value.trim())return;
 const stamp=checkpointRevision;busy.value=true;checkpointReport.value=null;checkpointError.value=false;
 try{
  const value=await invoke<{name:string;total:number;offset:number}>("inspect_transfer_checkpoint",{path:resumeFrom.value.trim(),confirmed:true});
  if(!disposed&&stamp===checkpointRevision)checkpointReport.value=value;
 }catch{if(!disposed&&stamp===checkpointRevision)checkpointError.value=true;}
 finally{if(!disposed)busy.value=false;}
}
async function loadDisplays(){
 if(busy.value||snapshot.value.active)return;busy.value=true;error.value="";
 try{displays.value=(await invoke<Display[]>("list_displays")).filter(d=>isView.value||secondaryControl.value||d.primary);displayId.value=null;extraDisplays.value=[];if(!displays.value.length)error.value=props.t("noDisplays");}
 catch(e){error.value=String(e);}finally{busy.value=false;}
}
async function loadTrusted(){
 if(!native||busy.value||!validHex(serverId.value))return;busy.value=true;error.value="";
 try{trusted.value=await invoke<Device[]>("trusted_list",{serverId:serverId.value.trim()});}
 catch(e){error.value=String(e);}finally{busy.value=false;}
}
async function readInvitation(){
 if(busy.value||snapshot.value.active)return;
 useCustom(false);
 if(busy.value||snapshot.value.active)return;busy.value=true;error.value="";
 try{const i=await invoke<Invitation>("invitation_parse",{code:invitation.value.trim()});role.value="controller";url.value=i.url;serverId.value=i.server_id;mode.value=i.mode;ca.value="";approved.value=false;
 // Apply target after reactive server/role watchers clear the old pin.
 await nextTick();peerId.value=i.device_id;peerKey.value=i.public_key;approved.value=false;
 }catch(e){error.value=String(e);}finally{busy.value=false;}
}
async function makeInvitation(){
 if(!snapshot.value.local_key||!snapshot.value.device_id||busy.value)return;busy.value=true;error.value="";
 try{invitation.value=await invoke<string>("invitation_create",{url:url.value.trim(),serverId:serverId.value.trim(),publicKey:snapshot.value.local_key,mode:mode.value});}catch(e){error.value=String(e);}finally{busy.value=false;}
}
async function clearFinished(retry=false){
 if(!canClearFinished.value)return;
 const code=retry?retryCode.value:null;
 const draft=code?lastAttempt.value:null;
 if(retry&&!code)return;
 busy.value=true;revision++;error.value="";
 try{
  const reset=await invoke<Snapshot>("routed_clear_finished",{slot:props.slot,confirmed:true});
  if(disposed)return;
  snapshot.value=reset;
  approved.value=false;submitted.value=false;chosen.value="";trusted.value=[];peerId.value="";peerKey.value="";
  transferPath.value="";resumeFrom.value="";checkpointPath.value="";
  catalogChoice.value=null;batchChoice.value=[];catalogQuery.value="";changes.value=[];parentIndex.value=null;fileIndex.value=null;newName.value="";
  reviewConfirmed.value=false;planConfirmed.value=false;powerConfirmed.value=false;
  armed.value=false;extended.value=draft?.extended??false;secondaryControl.value=false;sharedIdentity.value=false;persistent.value=draft?.persistent??(official.value&&role.value==="host"&&props.slot===0);clearPassword();connectionCode.value="";
  saveHistory.value=false;invitation.value="";displayId.value=null;extraDisplays.value=[];displays.value=[];portalSource.value="";
  // The endpoint and mode are a draft only; the next Prepare is explicit.
  lastAttempt.value=null;
  if(code){connectionCode.value=formatDeviceCode(code);await nextTick();if(!disposed)passwordInput.value?.focus();}

 }catch(e){if(!disposed)error.value=String(e);}finally{if(!disposed)busy.value=false;}
}
async function prepare(){
 if(!canPrepare.value)return;
 if(passwordMode.value){
   lastAttempt.value=captureRetryDraft(currentDraft());
   try{await command("routed_password_prepare",{role:role.value,mode:mode.value,url:url.value.trim(),serverId:serverId.value.trim(),displayId:role.value==="host"?displayId.value:null,relayOnly:relay.value,persistent:persistent.value,storageConsent:persistent.value,caPath:ca.value.trim()||null,quality:quality.value,extended:extended.value,deviceCode:role.value==="controller"?normalizeDeviceCode(connectionCode.value):null,password:reusePassword.value?"":connectionPassword.value,credentialAction:role.value==="host"?credentialAction.value:"temporary",repeat:role.value==="host"&&repeatPassword.value,confirmed:passwordConfirmed.value});}
  finally{passwordConfirmed.value=false;if(role.value==="controller"||!snapshot.value.active)clearPassword();}
  return;
 }
 lastAttempt.value=null;approved.value=false;submitted.value=false;catalogChoice.value=null;batchChoice.value=[];catalogQuery.value="";changes.value=[];parentIndex.value=null;fileIndex.value=null;newName.value="";reviewConfirmed.value=false;planConfirmed.value=false;powerConfirmed.value=false;
 return command("routed_prepare",{role:role.value,mode:mode.value,url:url.value.trim(),serverId:serverId.value.trim(),
 displayId:role.value==="host"&&isDisplay.value&&!portalHost.value?displayId.value:null,portalSource:portalHost.value?portalSource.value:null,powerAction:mode.value==="power"&&role.value==="controller"?powerAction.value:null,relayOnly:relay.value,persistent:platform.value?.os!=="linux"&&persistent.value,storageConsent:platform.value?.os!=="linux"&&persistent.value,caPath:ca.value.trim()||null,saveHistory:saveHistory.value,quality:quality.value,sender:isExchange.value?sender.value:null,transferPath:(["file","directory","catalog","catalog_batch"].includes(mode.value)||mode.value==="manage"&&role.value==="host")?transferPath.value.trim():null,volume:volume.value,extraDisplays:role.value==="host"&&isView.value&&!portalHost.value?extraDisplays.value:[],resumeFrom:fileReceiver.value?resumeFrom.value.trim()||null:null,checkpointPath:fileReceiver.value?checkpointPath.value.trim()||null:null,sharedIdentity:shareAvailable.value&&sharedIdentity.value,secondaryControl:canSecondary.value&&secondaryControl.value,extended:isDisplay.value&&extended.value,armed:armAvailable.value&&armed.value});
}
async function forgetSavedPassword(){
 if(!native||busy.value||snapshot.value.active||role.value!=="host"||!window.confirm(props.t("passwordForgetConfirm")))return;
 busy.value=true;error.value="";try{await invoke("routed_password_forget",{confirmed:true});credentialAction.value="temporary";clearPassword();}catch(e){error.value=String(e);}finally{busy.value=false;}
}
function confirm(){if(!canConfirm.value)return;submitted.value=true;return command("routed_confirm",{deviceId:peerId.value.trim(),peerKey:peerKey.value.trim(),approved:true});}
let stopDrop:(()=>void)|undefined;
onMounted(()=>{if(props.visible&&validDeviceCode(props.initialCode??""))void nextTick(()=>passwordInput.value?.focus());});
// Local saved-device review only. Reuse the complete server/peer pins; do
// not prepare/register/connect, infer permissions or persist a grant.
async function reviewSavedPeer(){
 const p=props.initialPeer;
 useCustom(false);
 if(!p||!native||busy.value||snapshot.value.active)return;
 url.value=p.url;serverId.value=p.server_id;ca.value="";role.value="controller";mode.value="view";approved.value=false;
 await nextTick();if(disposed||snapshot.value.active)return;
 peerId.value=p.device_id;peerKey.value=p.public_key;approved.value=false;
}
onMounted(()=>{window.addEventListener("online",networkChanged);window.addEventListener("offline",networkChanged);window.addEventListener("focus",windowFocused);void poll();if(native&&props.initialInvitation){invitation.value=props.initialInvitation;void readInvitation();}else if(native&&props.initialPeer)void reviewSavedPeer();if(native)void invoke<PlatformCaps>("platform_capabilities").then(c=>{if(!disposed){platform.value=c;if(c.os==="linux"){if(!official.value)persistent.value=false;sharedIdentity.value=false;}if(official.value&&role.value==="host"&&passwordEligible.value)void nextTick(randomPassword);}}).catch(e=>{if(!disposed)error.value=String(e);});timer=window.setInterval(poll,400);if(native)void getCurrentWebview().onDragDropEvent(event=>{
 if(event.payload.type!=="drop"||!props.visible||busy.value||snapshot.value.active||role.value!==sender.value||!["file","directory"].includes(mode.value))return;
 if(event.payload.paths.length!==1){error.value=props.t("dropSingle");return;}
 transferPath.value=event.payload.paths[0]??"";approved.value=false;
}).then(unlisten=>{if(disposed)unlisten();else stopDrop=unlisten;}).catch(()=>{});});
onBeforeUnmount(()=>{clearPassword();lastAttempt.value=null;disposed=true;window.removeEventListener("online",networkChanged);window.removeEventListener("offline",networkChanged);window.removeEventListener("focus",windowFocused);stopDrop?.();if(timer!==undefined)window.clearInterval(timer);if(native&&snapshot.value.active)void invoke("routed_disconnect",{slot:props.slot}).catch(()=>{});});
</script>
<template>
<section class="panel lan-panel" :class="{'file-workspace':props.initialMode==='file'}">
 <header class="preview-head session-command-bar" :class="{'session-command-active':snapshot.active}" :data-stage="snapshot.stage"><div><h2>{{ t("routedTitle") }}</h2><span class="status" role="status">{{ status }}</span></div><button v-if="snapshot.active" class="danger-text" :disabled="busy||snapshot.stage==='stopping'" @click="command('routed_disconnect')">{{ t("lanDisconnect") }}</button></header>
 <p v-if="error||snapshot.detail" class="error session-error" role="alert">{{ error||snapshot.detail }}</p>
 <p>{{ t("routedDescription") }}</p>
 <div v-if="offline" class="view-notice" role="status">{{ t("sessionOfflineHint") }}</div>
 <div v-if="pollUnavailable" class="view-notice" role="status">{{ t("sessionPollingNotice") }}</div>
 <div v-if="!snapshot.active&&['passed','failed','canceled'].includes(snapshot.stage)" class="view-notice session-reset">
  <p>{{ t("sessionResetNotice") }}</p><div class="actions"><button :disabled="!canClearFinished" @click="clearFinished()">{{ t("sessionReset") }}</button><button v-if="retryCode" class="primary" @click="clearFinished(true)">{{ t("sessionRetryDevice") }}</button></div><p v-if="retryCode" class="muted">{{ t("sessionRetryNotice") }}</p>
 </div>
 <TransferTask v-if="transferMode" :t="t" :snapshot="snapshot" :title="transferLabel" :busy="busy" :stale="pollUnavailable" :can-pause="canPauseTransfer" :can-stop="canStopTransfer" @pause="command('routed_transfer_pause',{paused:!snapshot.transfer_paused})" @stop="command('routed_disconnect')"/>
 <div v-if="props.initialMode==='file'" class="file-mode-bar">
  <button v-for="item in fileModes" :key="item.value" :aria-pressed="mode===item.value" :class="{selected:mode===item.value}" :disabled="busy||pollUnavailable||snapshot.active" @click="mode=item.value"><WorkspaceIcon name="files"/><span>{{ t(item.label) }}</span></button>
 </div>
 <div v-if="snapshot.active&&isDisplay" class="view-notice">{{ t(role==="host"?"routedHostNotice":"controlControllerNotice") }}</div>
 <details v-if="!official" class="connection-section" :open="!!initialInvitation||undefined"><summary>{{ t("invitationCode") }}</summary><div class="field"><label>{{ t("invitationCode") }}</label><textarea v-model="invitation" maxlength="2048" :readonly="snapshot.active" rows="2"/><div class="actions"><button :disabled="busy||pollUnavailable||snapshot.active||!invitation.trim()" @click="readInvitation">{{ t("invitationImport") }}</button><button :disabled="busy||pollUnavailable||role!=='host'||!snapshot.device_id||isExchange||mode==='audio'||mode==='clipboard_sync'||mode==='catalog'||mode==='catalog_batch'||mode==='manage'||mode==='power'" @click="makeInvitation">{{ t("invitationCreate") }}</button></div><p class="muted">{{ t("invitationNotice") }}</p></div></details>
 <div class="field">
  <label>{{ t("officialNode") }}</label>
  <div class="actions"><button type="button" data-server-choice="official" :aria-pressed="official" :class="{primary:official}" :disabled="busy||pollUnavailable||snapshot.active||props.initialMode==='file'||portalHost" @click="useOfficial">{{ t("officialNodeDefault") }}</button><button type="button" data-server-choice="custom" :aria-pressed="!official" :class="{primary:!official}" :disabled="busy||pollUnavailable||snapshot.active" @click="useCustom()">{{ t("officialNodeCustom") }}</button></div>
  <p v-if="official" class="muted">{{ t("officialNodeNotice") }}</p>
  <ServerPreflight v-if="official" :t="t" :url="url" :server-id="serverId" :disabled="busy||pollUnavailable||snapshot.active" @active="busy=$event"/>
  <details v-if="!official" class="connection-section" open><summary>{{ t("officialAdvanced") }}</summary>
  <label :for="'connection-url-'+slot">{{ t("presenceUrl") }}</label><input :id="'connection-url-'+slot" v-model="url" placeholder="wss://…/v1/ws" maxlength="512" :disabled="busy||pollUnavailable||snapshot.active"/>
  <label :for="'connection-server-id-'+slot">{{ t("presenceServerId") }}</label><input :id="'connection-server-id-'+slot" v-model="serverId" maxlength="64" class="key-input" :disabled="busy||pollUnavailable||snapshot.active"/>
  <ServerProfiles :t="t" :url="url" :server-id="serverId" :disabled="busy||pollUnavailable||snapshot.active" @apply="p=>{url=p.url;serverId=p.server_id;ca='';trusted=[];chosen='';peerId='';peerKey='';approved=false;}"/>
  <ServerPreflight :t="t" :url="url" :server-id="serverId" :ca-path="ca" :disabled="busy||pollUnavailable||snapshot.active" @active="busy=$event"/>
  <label :for="'connection-ca-'+slot">{{ t("routedCa") }}</label><input :id="'connection-ca-'+slot" v-model="ca" maxlength="1024" :disabled="busy||pollUnavailable||snapshot.active"/>
  <p class="muted">{{ t("privateCaNotice") }}</p></details>
  <label>{{ t("sessionProfile") }}</label><select v-model="mode" :disabled="busy||pollUnavailable||snapshot.active"><option value="test">{{ t("secureTest") }}</option><option value="view">{{ t("screenView") }}</option><option value="control">{{ t("controlMode") }}</option><option value="av_view">{{ t("avView") }}</option><option value="av_control">{{ t("avControl") }}</option><option value="file">{{ t("exchangeFile") }}</option><option value="directory">{{ t("exchangeDirectory") }}</option><option value="catalog">{{ t("catalogMode") }}</option><option value="catalog_batch">{{ t("catalogBatchMode") }}</option><option value="manage">{{ t("manageMode") }}</option><option value="power">{{ t("powerMode") }}</option><option value="text">{{ t("exchangeText") }}</option><option value="clipboard_sync">{{ t("clipboardSync") }}</option><option value="png">{{ t("exchangeImage") }}</option><option value="audio">{{ t("audioMode") }}</option></select>
  <label>{{ t("lanRole") }}</label><select v-model="role" :disabled="busy||pollUnavailable||snapshot.active"><option value="controller">{{ t("lanController") }}</option><option value="host">{{ t("lanHost") }}</option></select>
  <label v-if="passwordEligible&&!official" class="check-label"><input type="checkbox" v-model="passwordMode" :disabled="busy||pollUnavailable||snapshot.active"/>{{ t("passwordAccessMode") }}</label>
  <div v-if="passwordMode" class="field">
   <p class="muted">{{ t("passwordAccessNotice") }}</p>
    <template v-if="role==='controller'"><label :for="'connection-code-'+slot">{{ t("passwordDeviceCode") }}</label><input :id="'connection-code-'+slot" v-model="connectionCode" maxlength="64" class="key-input" :disabled="busy||snapshot.active" autocomplete="off" autocapitalize="none" spellcheck="false" :aria-invalid="connectionCode.length>0&&!validCode" :aria-describedby="connectionCode.length>0&&!validCode?'connection-code-error-'+slot:undefined" @blur="connectionCode=formatDeviceCode(connectionCode)"/><p v-if="connectionCode.length>0&&!validCode" :id="'connection-code-error-'+slot" class="error">{{ t("quickCodeInvalid") }}</p></template>
   <template v-if="role==='host'"><label>{{ t("passwordStorageMode") }}</label><select v-model="credentialAction" :disabled="busy||snapshot.active"><option value="temporary">{{ t("passwordTemporary") }}</option><option value="save">{{ t("passwordSave") }}</option><option value="reuse">{{ t("passwordReuse") }}</option></select>
   <button type="button" :disabled="busy||snapshot.active" @click="forgetSavedPassword">{{ t("passwordForget") }}</button></template>
    <template v-if="!reusePassword"><label :for="'connection-password-'+slot">{{ t("passwordConnectionSecret") }}</label>
    <div class="actions password-actions"><input :id="'connection-password-'+slot" ref="passwordInput" :type="showPassword?'text':'password'" v-model="connectionPassword" maxlength="256" :readonly="busy||snapshot.active" autocomplete="new-password" @input="passwordConfirmed=false"/><button type="button" :aria-controls="'connection-password-'+slot" :aria-pressed="showPassword" @click="showPassword=!showPassword">{{ t(showPassword?"passwordHide":"passwordShow") }}</button><button v-if="role==='host'" :disabled="busy||snapshot.active" @click="randomPassword">{{ t("passwordGenerate") }}</button></div></template>
   <template v-if="role==='host'"><label class="check-label"><input type="checkbox" v-model="repeatPassword" :disabled="busy||snapshot.active"/>{{ t("passwordRepeat") }}</label>
   <p class="muted">{{ t(repeatPassword?"passwordRepeatNotice":"passwordHostNotice") }}</p>
   <p v-if="snapshot.service_running" class="muted">{{ t("passwordRepeatActive") }} · {{ t("serviceCompleted") }}: {{ snapshot.service_completed??0 }}</p></template>
   <label class="check-label"><input type="checkbox" v-model="passwordConfirmed" :disabled="busy||snapshot.active"/>{{ t("passwordApproveScope") }}</label>
  </div>
  <div v-if="mode==='power'" class="field"><p>{{ t("powerNotice") }}</p><template v-if="role==='controller'"><label>{{ t("powerAction") }}</label><select v-model="powerAction" :disabled="busy||pollUnavailable||snapshot.active"><option value="restart">{{ t("powerRestart") }}</option><option value="shutdown">{{ t("powerShutdown") }}</option></select></template></div>
  <p v-if="isWayland&&isDisplay" class="muted">{{ t(mode==="control"&&role==="host"?"waylandControlNotice":"waylandViewNotice") }}</p>
  <div v-if="portalHost" class="field">
    <label>{{ t("portalSource") }}</label>
    <select v-model="portalSource" :disabled="busy||pollUnavailable||snapshot.active||!platform?.wayland_portal"><option value="">{{ t("select") }}</option><option v-if="platform?.portal_sources.includes('monitor')" value="monitor">{{ t("portalMonitor") }}</option><option v-if="mode==='view'&&platform?.portal_sources.includes('window')" value="window">{{ t("portalWindow") }}</option><option v-if="mode==='view'&&platform?.portal_sources.includes('virtual')" value="virtual">{{ t("portalVirtual") }}</option></select>
    <p class="muted">{{ t("portalNotice") }} <span v-if="platform?.portal_detail">{{ platform.portal_detail }}</span></p>
  </div>
  <template v-if="role==='host'&&isDisplay&&!isWayland">
   <label v-if="canSecondary&&!passwordMode" class="check-label"><input type="checkbox" v-model="secondaryControl" :disabled="busy||pollUnavailable||snapshot.active" @change="displayId=null;displays=[]"/>{{ t("secondaryControl") }}</label>
   <p v-if="canSecondary&&secondaryControl" class="muted">{{ t("secondaryNotice") }}</p>
   <label>{{ t("display") }}</label><div class="actions"><select v-model="displayId" :disabled="busy||pollUnavailable||snapshot.active"><option :value="null" disabled>{{ t("select") }}</option><option v-for="d in displays" :key="d.id" :value="d.id">{{ d.name }} · {{ d.width }} × {{ d.height }}</option></select><button :disabled="busy||pollUnavailable||snapshot.active" @click="loadDisplays">{{ t("refresh") }}</button></div>
   <template v-if="isView&&displayId!==null&&!passwordMode"><label>{{ t("extraDisplays") }}</label><label v-for="d in displays.filter(x=>x.id!==displayId)" :key="d.id" class="check-label"><input type="checkbox" v-model="extraDisplays" :value="d.id" :disabled="busy||pollUnavailable||snapshot.active||(extraDisplays.length>=3&&!extraDisplays.includes(d.id))"/>{{ d.name }} · {{ d.width }} × {{ d.height }}</label><p class="muted">{{ t("extraDisplaysNotice") }}</p></template>
  </template>
  <template v-if="isExchange"><label>{{ t("exchangeSender") }}</label><select v-model="sender" :disabled="busy||pollUnavailable||snapshot.active"><option value="controller">{{ t("lanController") }}</option><option value="host">{{ t("lanHost") }}</option></select>
   <div v-if="mode==='file'||mode==='directory'" class="transfer-panes">
    <section class="transfer-pane"><header><WorkspaceIcon name="remote"/><strong>{{ t("catalogLocal") }}</strong></header>
     <label>{{ t(mode==="directory"?(role===sender?"directorySource":"directoryDestination"):(role===sender?"exchangeSource":"exchangeDestination")) }}</label><div class="actions"><input v-model="transferPath" maxlength="2048" :disabled="busy||pollUnavailable||snapshot.active"/><button :disabled="busy||pollUnavailable||snapshot.active||!native" @click="chooseTransferFile">{{ t(mode==="directory"&&role===sender?"directoryChoose":"exchangeChooseFile") }}</button></div><p v-if="role===sender" class="muted">{{ t("dropSingle") }}</p>
    </section>
    <section class="transfer-pane remote-destination"><header><WorkspaceIcon name="devices"/><strong>{{ t("catalogPeer") }}</strong></header><strong>{{ t(role===sender?"exchangeDestination":"exchangeSource") }}</strong><p class="muted">{{ t("catalogPeerSelect") }}</p></section>
   </div><p v-if="mode==='directory'" class="muted">{{ t("directoryNotice") }}</p><p class="muted">{{ t("exchangeNotice") }}</p></template>
  <div v-if="mode==='catalog'||mode==='catalog_batch'" class="field">
    <label>{{ t(role==="host"?"catalogRoot":mode==="catalog_batch"?"directoryDestination":"exchangeDestination") }}</label>
    <div class="actions"><input v-model="transferPath" maxlength="2048" :disabled="busy||pollUnavailable||snapshot.active"/><button :disabled="busy||pollUnavailable||snapshot.active||!native" @click="chooseTransferFile">{{ t(role==="host"?"directoryChoose":"exchangeChooseFile") }}</button></div>
    <p class="muted">{{ t(mode==="catalog_batch"?"catalogBatchNotice":"catalogNotice") }}</p>
  </div>
  <div v-if="mode==='manage'" class="field">
    <template v-if="role==='host'"><label>{{ t("manageRoot") }}</label><div class="actions"><input v-model="transferPath" maxlength="2048" :disabled="busy||pollUnavailable||snapshot.active"/><button :disabled="busy||pollUnavailable||snapshot.active||!native" @click="chooseTransferFile">{{ t("directoryChoose") }}</button></div></template>
    <p class="muted">{{ t("manageNotice") }}</p>
  </div>
  <template v-if="fileReceiver">
    <label>{{ t("resumeExisting") }}</label><div class="actions"><input v-model="resumeFrom" maxlength="2048" :disabled="busy||pollUnavailable||snapshot.active"/><button :disabled="busy||pollUnavailable||snapshot.active||!native" @click="chooseCheckpoint(false)">{{ t("exchangeChooseFile") }}</button></div>
    <div v-if="resumeFrom.trim()" class="checkpoint-review">
     <button :disabled="busy||pollUnavailable||snapshot.active||!native" @click="inspectCheckpoint">{{ t("checkpointInspect") }}</button>
     <button :disabled="busy||pollUnavailable||snapshot.active" @click="resumeFrom=''">{{ t("checkpointClear") }}</button>
     <div v-if="checkpointReport" class="preflight-report" role="status">
      <strong>{{ t("checkpointValid") }}</strong><span class="asset-name">{{ checkpointReport.name }}</span>
      <span>{{ checkpointReport.offset.toLocaleString() }} / {{ checkpointReport.total.toLocaleString() }} B</span>
      <progress :max="checkpointReport.total" :value="checkpointReport.offset" :aria-label="t('resumeOffset')"/>
      <p class="muted">{{ t("checkpointAdvisory") }}</p>
     </div>
     <p v-if="checkpointError" class="error" role="alert">{{ t("checkpointInvalid") }}</p>
    </div>
    <label>{{ t("resumeSave") }}</label><div class="actions"><input v-model="checkpointPath" maxlength="2048" :disabled="busy||pollUnavailable||snapshot.active"/><button :disabled="busy||pollUnavailable||snapshot.active||!native" @click="chooseCheckpoint(true)">{{ t("exchangeChooseFile") }}</button></div>
    <p class="muted">{{ t("resumeNotice") }}</p>
  </template>
  <p v-if="mode==='clipboard_sync'" class="view-notice">{{ t("clipboardSyncNotice") }}</p>
  <template v-if="hasAudio"><label>{{ t("audioVolume") }}: {{ volume }}%</label><input type="range" v-model.number="volume" min="0" max="100" :disabled="busy||pollUnavailable||(snapshot.active&&(role==='host'||snapshot.stage!=='connected'))" @change="snapshot.stage==='connected'&&role==='controller'&&command('routed_audio_volume',{volume})"/><p class="muted">{{ t("audioNotice") }}</p></template>
  <template v-if="isDisplay||mode==='test'"><label>{{ t("qualityPreset") }}</label><select v-model="quality" :disabled="busy||pollUnavailable||snapshot.active"><option value="compat">540p · 10 fps</option><option value="low">480p · 15 fps</option><option value="balanced">720p · 30 fps</option><option value="high">1080p · 30 fps</option><option value="qhd">1440p · 30 fps</option><option value="uhd">2160p · 30 fps</option></select><p class="muted">{{ t("qualityNotice") }}</p></template>
  <label v-if="armAvailable&&!passwordMode" class="check-label"><input type="checkbox" v-model="armed" :disabled="busy||pollUnavailable||snapshot.active"/>{{ t("armedHost") }}</label>
  <p v-if="armAvailable&&armed" class="muted">{{ t("armedNotice") }}</p>
  <label v-if="isDisplay&&!official" class="check-label"><input type="checkbox" v-model="extended" :disabled="busy||pollUnavailable||snapshot.active"/>{{ t("extendedSession") }}</label>
  <p v-if="isDisplay&&extended" class="muted">{{ t("extendedNotice") }}</p>
  <label v-if="!official" class="check-label"><input type="checkbox" v-model="relay" :disabled="busy||pollUnavailable||snapshot.active"/>{{ t("routedRelay") }}</label>
  <label class="check-label"><input type="checkbox" v-model="persistent" :disabled="busy||pollUnavailable||snapshot.active"/>{{ t(passwordMode?"passwordStableIdentity":"presenceStorageConsent") }}</label>
  <label v-if="shareAvailable&&!passwordMode" class="check-label"><input type="checkbox" v-model="sharedIdentity" :disabled="busy||pollUnavailable||snapshot.active"/>{{ t("sharedIdentity") }}</label>
  <p v-if="shareAvailable&&sharedIdentity" class="muted">{{ t("sharedIdentityNotice") }}</p>
  <button v-if="persistent&&(platform?.os!=='linux'||passwordMode)" :disabled="busy||pollUnavailable||snapshot.active||!native" @click="prepareSlotIdentity">{{ t("identityPrepare") }}</button>
  <template v-if="enrollment&&persistent"><label>{{ t("identityEnrollment") }}</label><input readonly :value="enrollment.device_id" class="key-input"/><label>{{ t("trustPublicKey") }}</label><input readonly :value="enrollment.public_key" class="key-input"/></template>
  <label class="check-label"><input type="checkbox" v-model="saveHistory" :disabled="busy||pollUnavailable||snapshot.active"/>{{ t(["file","directory","catalog","catalog_batch"].includes(mode)?"transferSaveReceipt":"deviceSaveHistory") }}</label>
   <div v-if="passwordMode&&snapshot.stage==='idle'&&!snapshot.active" class="connection-checklist" :aria-label="t('connectionChecklist')"><strong>{{ t("connectionChecklist") }}</strong><ul><li v-for="item in passwordChecklist" :key="item.label" :data-ready="item.ready"><span aria-hidden="true">{{ item.ready?'✓':'○' }}</span><span>{{ t(item.label) }}</span><span class="visually-hidden">{{ t(item.ready?'runtimePassed':'runtimeNotReady') }}</span></li></ul><p v-if="!official" class="muted">{{ t("connectionServerCheck") }}</p><p class="muted" role="status">{{ t(!native?'browser':pollUnavailable?'sessionPollingNotice':busy?'sessionWorking':canPrepare?'connectionReady':'connectionPending') }}</p></div>
   <div class="actions"><button class="primary" :disabled="!canPrepare" @click="prepare">{{ t(passwordMode?"passwordConnect":"routedPrepare") }}</button><button :disabled="busy||!snapshot.active||snapshot.stage==='stopping'" @click="command('routed_disconnect')">{{ t("lanDisconnect") }}</button></div>
 </div>
 <div v-if="passwordMode&&snapshot.device_id" class="field"><label>{{ t("passwordDeviceCode") }}</label><input readonly :value="snapshot.device_id.slice(0,20).match(/.{1,4}/g)?.join('-')" class="key-input"/></div>
 <div v-if="!passwordMode&&snapshot.local_key" class="field"><label>{{ t("lanLocalKey") }}</label><input readonly :value="snapshot.local_key" class="key-input"/><label v-if="snapshot.device_id">{{ t("presenceDeviceId") }}</label><input v-if="snapshot.device_id" readonly :value="snapshot.device_id" class="key-input"/></div>
 <div v-if="!passwordMode&&snapshot.stage==='awaiting_approval'&&snapshot.device_id" class="field">
  <label>{{ t("trustTitle") }}</label><div class="actions"><select v-model="chosen" :disabled="busy||pollUnavailable||submitted"><option value="">{{ t("routedManual") }}</option><option v-for="d in trusted" :key="d.device_id" :value="d.device_id">{{ d.label }} · {{ d.device_id.slice(0,12) }}…</option></select><button :disabled="busy||pollUnavailable||submitted" @click="loadTrusted">{{ t("refresh") }}</button></div>
  <label>{{ t("routedPeerId") }}</label><input v-model="peerId" maxlength="64" class="key-input" :disabled="busy||pollUnavailable||submitted||!!chosen"/>
  <label>{{ t("lanPeerKey") }}</label><input v-model="peerKey" maxlength="64" class="key-input" :disabled="busy||pollUnavailable||submitted||!!chosen"/>
  <p class="muted">{{ t("routedVerify") }}</p>
  <label class="check-label"><input type="checkbox" v-model="approved" :disabled="busy||pollUnavailable||submitted"/>{{ t(mode==="power"?(role==="host"?"powerHostConsent":"powerControllerConsent"):mode==="manage"?(role==="host"?"manageHostConsent":"manageControllerConsent"):canSecondary&&secondaryControl?(isAv?"secondaryAvConsent":"secondaryConsent"):isAv?(isView?(role==="host"?"avViewHostConsent":"avViewControllerConsent"):(role==="host"?"avControlHostConsent":"avControlControllerConsent")):mode==="catalog_batch"?(role==="host"?"catalogBatchHostConsent":"catalogBatchControllerConsent"):mode==="catalog"?(role==="host"?"catalogHostConsent":"catalogControllerConsent"):mode==="clipboard_sync"?"clipboardSyncConsent":mode==="audio"?(role==="host"?"audioSendConsent":"audioPlayConsent"):isExchange?(role===sender?"exchangeSendConsent":"exchangeReceiveConsent"):mode==="test"?"routedTestConsent":mode==="view"?(role==="host"?(extraDisplays.length?"multiDisplayConsent":"viewHostConsent"):"viewControllerConsent"):(role==="host"?"controlHostConsent":"controlControllerConsent")) }}</label>
  <p v-if="snapshot.armed" class="muted">{{ t("armedConfirm") }}</p>
  <p v-if="portalHost" class="muted">{{ t(mode==="control"?"portalControlConsent":"portalConsent") }}</p>
  <p v-if="snapshot.extended" class="muted">{{ t("extendedConsent") }}</p>
  <button class="primary" :disabled="!canConfirm" @click="confirm">{{ t("lanApprove") }}</button>
 </div>
 <div v-if="mode==='power'&&role==='host'&&snapshot.power_review" class="field">
   <label>{{ t("powerReview") }}: {{ t(powerLabel(snapshot.power_review.action)) }}</label>
   <p class="muted">{{ t("powerReviewNotice") }}</p>
   <label class="check-label"><input type="checkbox" v-model="powerConfirmed" :disabled="busy||pollUnavailable||!snapshot.active||snapshot.power_approved"/>{{ t("powerExactConfirm") }}</label>
   <button :disabled="busy||pollUnavailable||!snapshot.active||!powerConfirmed||snapshot.power_approved" @click="command('routed_power_approve',{token:snapshot.power_review.token,action:snapshot.power_review.action,confirmed:true})">{{ t("powerApprove") }}</button>
 </div>
 <p v-if="snapshot.power_accepted" class="muted">{{ t("powerAccepted") }}: {{ t(powerLabel(snapshot.power_accepted)) }}</p>
 <p v-if="snapshot.power_os_submitted" class="muted">{{ t("powerSubmitted") }}</p>
 <p v-if="snapshot.armed&&snapshot.stage==='listening'" class="view-notice">{{ t("armedWaiting") }} — {{ t("armedNotice") }}</p>
 <div v-if="role==='host'&&snapshot.stage==='connected'&&snapshot.privacy_available" class="field">
   <label>{{ t("localPrivacyPause") }}</label><p class="muted">{{ t(snapshot.privacy_pending!=null?"privacyPending":snapshot.privacy_paused?"privacyPaused":"privacyPauseNotice") }}</p>
   <button :disabled="busy||pollUnavailable||snapshot.privacy_pending!=null" @click="command('routed_privacy_change',{paused:!snapshot.privacy_paused,confirmed:true})">{{ t(snapshot.privacy_paused?"privacyResume":"privacyPause") }}</button>
 </div>
 <div v-if="!pollUnavailable&&snapshot.stage==='connected'&&isDisplay" class="field"><label>{{ t("networkStats") }}</label><p class="muted">{{ t("networkBitrate") }}: {{ snapshot.network_bps==null?"—":(snapshot.network_bps/1000000).toFixed(2)+" Mb/s" }} · RTT: {{ snapshot.rtt_ms==null?"—":snapshot.rtt_ms+" ms" }} · {{ t("networkLoss") }}: {{ snapshot.loss_pct==null?"—":snapshot.loss_pct.toFixed(2)+"%" }} · {{ t("networkRoute") }}: {{ snapshot.route_type==="relay"?"TURN":snapshot.route_type==="direct"?"P2P":"—" }}</p></div>
 <p v-if="snapshot.extended&&snapshot.stream_quality" class="muted">{{ t("streamRequested") }}: {{ snapshot.stream_quality }} · {{ t("streamActual") }}: {{ snapshot.stream_decoded??"—" }}</p>
 <p v-if="!pollUnavailable&&snapshot.decoded_fps!=null" class="muted">{{ t("decodedFps") }}: {{ snapshot.decoded_fps.toFixed(1) }} · {{ t("decodedThroughput") }}: {{ snapshot.decoded_bps==null?"—":(snapshot.decoded_bps/1000000).toFixed(1)+" Mb/s" }}</p>
 <div v-if="mode==='manage'&&role==='controller'&&snapshot.catalog_ready" class="field">
  <label>{{ t("catalogTitle") }} ({{ snapshot.catalog?.length??0 }})</label>
  <input v-model="catalogQuery" :placeholder="t('deviceSearch')"/>
  <FileCatalog :t="t" :entries="snapshot.catalog??[]" :selected="[]" :limit="1" :disabled="true" inspect-only/>
  <label>{{ t("manageAction") }}</label>
  <select v-model="operation" :disabled="busy||pollUnavailable||!managedEditable"><option value="create_folder">{{ t("manageCreateFolder") }}</option><option value="create_file">{{ t("manageCreateFile") }}</option><option value="rename">{{ t("manageRename") }}</option><option value="recycle">{{ t("manageRecycle") }}</option><option value="restore">{{ t("manageRestore") }}</option></select>
  <select v-if="manageFile" v-model="fileIndex" :disabled="busy||pollUnavailable||!managedEditable"><option :value="null">{{ t("select") }}</option><option v-for="{entry,index} in catalogRows.filter(x=>operation==='restore'?recoverable(x.entry.parts):!recoveryRoot(x.entry.parts))" :key="index" :value="index">{{ entry.parts.join("/") }}</option></select>
  <select v-if="!manageFile||operation==='restore'" v-model="parentIndex" :disabled="busy||pollUnavailable||!managedEditable"><option :value="null">{{ t("manageRootLevel") }}</option><option v-for="{entry,index} in catalogRows.filter(x=>x.entry.directory&&!recoveryRoot(x.entry.parts))" :key="index" :value="index">{{ entry.parts.join("/") }}</option></select>
  <input v-if="operation!=='recycle'" v-model="newName" maxlength="96" :placeholder="t('manageNewName')" :disabled="busy||pollUnavailable||!managedEditable"/>
  <button :disabled="busy||pollUnavailable||!managedEditable||changes.length>=4||(manageFile&&fileIndex===null)||(operation!=='recycle'&&!newName.trim())" @click="appendChange">{{ t("manageAdd") }}</button>
  <label>{{ t("manageProposed") }} ({{ changes.length }}/4)</label>
  <div v-for="(c,i) in changes" :key="i" class="actions" style="overflow-wrap:anywhere"><span>{{ t(actionName(c.op)) }}: {{ describeChange(c) }}</span><button :disabled="busy||pollUnavailable||!managedEditable" @click="changes.splice(i,1);planConfirmed=false">{{ t("trustRemove") }}</button></div>
  <label class="check-label"><input type="checkbox" v-model="planConfirmed" :disabled="!managedEditable||busy"/>{{ t("manageSendConfirm") }}</label>
  <button class="primary" :disabled="busy||pollUnavailable||!managedEditable||!changes.length||!planConfirmed" @click="command('routed_manage_submit',{plan:{changes},confirmed:true})">{{ t("manageSend") }}</button>
  <p v-if="snapshot.manage_submitted" class="muted">{{ t("manageWaiting") }}</p>
 </div>
 <div v-if="mode==='manage'&&role==='host'&&snapshot.manage_review" class="field">
  <label>{{ t("manageReview") }}</label><p>{{ t("manageReviewNotice") }}</p>
  <div v-for="(r,i) in snapshot.manage_review.items" :key="i" style="overflow-wrap:anywhere;padding:6px 0"><strong>{{ t(actionName(r.operation)) }}</strong><div v-if="r.source">{{ r.source.join("/") }} →</div><div>{{ r.destination.join("/") }}</div><div v-if="r.subtree_entries!=null" class="muted">{{ t("directoryEntries") }}: {{ r.subtree_entries }} · {{ r.subtree_bytes??0 }} B</div></div>
  <p v-if="snapshot.manage_review.recovery" class="muted">{{ t("manageRecovery") }}: {{ snapshot.manage_review.recovery }}</p>
  <label class="check-label"><input type="checkbox" v-model="reviewConfirmed" :disabled="busy||pollUnavailable||snapshot.manage_approved||!snapshot.active"/>{{ t("manageExactConfirm") }}</label>
  <button class="primary" :disabled="busy||pollUnavailable||!snapshot.active||snapshot.manage_approved||!reviewConfirmed" @click="command('routed_manage_approve',{token:snapshot.manage_token,confirmed:true})">{{ t("manageApprove") }}</button>
 </div>
 <p v-if="snapshot.manage_applied!=null" class="muted">{{ t("manageApplied") }}: {{ snapshot.manage_applied }}</p>
 <div v-if="(mode==='catalog'||mode==='catalog_batch')&&role==='controller'&&snapshot.catalog_ready" class="field">
   <h2>{{ t("catalogTitle") }} ({{ snapshot.catalog?.length??0 }})</h2>
   <div class="transfer-panes catalog-workspace">
    <section class="transfer-pane"><header><WorkspaceIcon name="remote"/><strong>{{ t("catalogLocal") }}</strong></header>
     <label>{{ t(mode==="catalog_batch"?"directoryDestination":"exchangeDestination") }}</label><input readonly :value="transferPath"/>
     <div class="catalog-selection"><strong>{{ t("catalogSelection") }} ({{ selectedCatalog.length }})</strong>
      <div v-for="{entry,index} in selectedCatalog" :key="index" class="selected-file"><span>{{ entry.parts.join("/") }}</span><small>{{ entry.size.toLocaleString() }} B</small><button class="catalog-remove" :disabled="busy||pollUnavailable||!snapshot.active||snapshot.stage!=='connected'||snapshot.catalog_selected!=null" :aria-label="t('catalogRemoveSelection')+': '+entry.parts.join('/')" :title="t('catalogRemoveSelection')" @click="chooseCatalog(selectedCatalog.filter(r=>r.index!==index).map(r=>r.index))">×</button></div>
      <p v-if="!selectedCatalog.length" class="muted">{{ t("catalogChooseFiles") }}</p>
     </div>
     <button v-if="mode==='catalog_batch'" class="primary" :disabled="busy||pollUnavailable||!snapshot.active||snapshot.stage!=='connected'||batchChoice.length===0||snapshot.catalog_selected!=null" @click="command('routed_catalog_batch_select',{indexes:batchChoice,confirmed:true})">{{ t("catalogBatchDownload") }} ({{ batchChoice.length }}/4)</button>
     <button v-else class="primary" :disabled="busy||pollUnavailable||!snapshot.active||snapshot.stage!=='connected'||catalogChoice===null||snapshot.catalog_selected!=null" @click="command('routed_catalog_select',{index:catalogChoice,confirmed:true})">{{ t("catalogDownload") }}</button>
    </section>
    <section class="transfer-pane"><header><WorkspaceIcon name="files"/><strong>{{ t("catalogPeer") }}</strong></header>
     <FileCatalog :t="t" :entries="snapshot.catalog??[]" :selected="mode==='catalog_batch'?batchChoice:catalogChoice===null?[]:[catalogChoice]" :limit="mode==='catalog_batch'?4:1" :disabled="busy||pollUnavailable||!snapshot.active||snapshot.stage!=='connected'||snapshot.catalog_selected!=null" @change="chooseCatalog"/>
    </section>
   </div>
 </div>
 <p v-if="snapshot.clipboard_sent!=null" class="muted">{{ t("clipboardSyncCounts") }}: {{ snapshot.clipboard_sent }} / {{ snapshot.clipboard_received??0 }}</p>
 <p v-if="snapshot.directory_entries!=null" class="muted">{{ t("directoryEntries") }}: {{ snapshot.directory_entries }}</p>
 <p v-if="snapshot.input_released" class="muted">{{ t("controlReleased") }}</p>
 <p v-if="!native" class="muted">{{ t("browser") }}</p>
</section>
</template>
