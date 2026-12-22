<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { invoke, isTauri } from "@tauri-apps/api/core";
import type { TextKey } from "./i18n";
import {localeChoices,systemLocale,translate,coverage,type Language} from "./locales";
import LanPanel from "./LanPanel.vue";
import PresencePanel from "./PresencePanel.vue";
import RoutedPanel from "./RoutedPanel.vue";
import ServicePanel from "./ServicePanel.vue";
import RuntimePanel from "./RuntimePanel.vue";
import UpdatePanel from "./UpdatePanel.vue";
import WorkspaceIcon from "./WorkspaceIcon.vue";
import DeviceWorkspace from "./DeviceWorkspace.vue";
import ProfileLibrary from "./ProfileLibrary.vue";
import SessionSupport from "./SessionSupport.vue";
import OfflineRelease from "./OfflineRelease.vue";
import ReadinessPanel from "./ReadinessPanel.vue";
import {normalizeDeviceCode,validDeviceCode} from "./device-code";

type Theme = "system" | "light" | "gray" | "dark" | "black";
type Page = "remote" | "lan" | "routed" | "devices" | "history" | "files" | "server" | "diagnostics" | "service" | "preferences";
type Permission = "granted" | "required" | "system_managed";
type Display = { id: number; name: string; width: number; height: number; primary: boolean };

function preference<T extends string>(key: string, values: readonly T[], fallback: T): T {
  try {
    const value = localStorage.getItem(key);
    return values.includes(value as T) ? value as T : fallback;
  } catch { return fallback; }
}
const language = ref<Language>(preference<Language>("remote-ex.language", ["system",...localeChoices.map(x=>x.id)], "system"));
const theme = ref<Theme>(preference("remote-ex.theme", ["system", "light", "gray", "dark", "black"], "system"));
const active = ref<Page>("remote");
const lanActive = ref(false);
const currentSlot=ref(0),slotActive=ref([false,false,false]);
type SlotSummary={status:TextKey;mode:TextKey;active:boolean;percent:number|null};
const slotSummary=ref<(SlotSummary|null)[]>([null,null,null]);
const liveSlots=computed(()=>slotSummary.value.filter(s=>s?.active).length);
const routedActive=computed(()=>slotActive.value.some(Boolean));
const serviceActive=ref(false);
const sessionActive=computed(()=>lanActive.value||routedActive.value||serviceActive.value);
const presenceActive = ref(false);
const libraryActive = ref(false);
type Target={url:string;server_id:string;device_id:string;public_key:string};
const inviteDraft=ref(""),initialInvitation=ref(""),initialRole=ref<"host"|"controller">("controller"),initialPeer=ref<Target|null>(null);
const quickCode=ref(""),quickMode=ref<"view"|"control">("view"),initialCode=ref(""),initialMode=ref<"view"|"control">("view");
const quickCodeValid=computed(()=>validDeviceCode(quickCode.value));
const sessionTabs=ref<HTMLElement|null>(null);
const navLocked=computed(()=>busy.value||sessionActive.value||presenceActive.value||libraryActive.value);
const native = isTauri();
const systemLanguage = ref(systemLocale(navigator.languages?.length?navigator.languages:[navigator.language]));
const refreshLanguage=()=>{systemLanguage.value=systemLocale(navigator.languages?.length?navigator.languages:[navigator.language]);};
const locale = computed(() => language.value === "system" ? systemLanguage.value : language.value);
const translationCoverage=computed(()=>coverage(locale.value));
const t = (key: TextKey) => translate(locale.value,key);
const buildLabel=ref("EX Remote");
onMounted(()=>{window.addEventListener("languagechange",refreshLanguage);if(native)void invoke<{version:string;tag:string|null;commit:string|null}>("build_info").then(b=>{buildLabel.value=b.tag??(b.version+" · "+(b.commit?.slice(0,8)??"dev"));}).catch(()=>{});});
onBeforeUnmount(()=>window.removeEventListener("languagechange",refreshLanguage));
watch(locale,value=>{if(native)void invoke("set_viewer_locale",{locale:value}).catch(()=>{});},{immediate:true});
watch(theme,value=>{if(native)void invoke("set_viewer_theme",{theme:value}).catch(()=>{});},{immediate:true});
watch([language, theme,locale], ([lang, mode]) => {
  try {
    localStorage.setItem("remote-ex.language", lang);
    localStorage.setItem("remote-ex.theme", mode);
  } catch { /* Private webviews may disable local storage. */ }
  document.documentElement.dataset.theme = mode;
  document.documentElement.lang = localeChoices.find(x=>x.id===locale.value)?.lang??"en";
}, { immediate: true });

const displays = ref<Display[]>([]);
const selected = ref<number | null>(null);
const permission = ref<Permission | null>(null);
const busy = ref(false);
const error = ref("");
const previewUrl = ref("");
const previewSize = ref("");
const permissionText = computed(() => t(permission.value === "granted" ? "permissionGranted" :
  permission.value === "required" ? "permissionRequired" : permission.value === "system_managed" ? "permissionSystem" : "permissionUnknown"));
function clearPreview() {
  if (previewUrl.value) URL.revokeObjectURL(previewUrl.value);
  previewUrl.value = "";
  previewSize.value = "";
}
onBeforeUnmount(clearPreview);
async function operation(task: () => Promise<void>) {
  if (busy.value) return;
  error.value = "";
  if (!native) { error.value = t("browser"); return; }
  busy.value = true;
  try { await task(); } catch (e) {
    error.value = typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
  } finally { busy.value = false; }
}
async function checkPermission(request = false) {
  await operation(async () => {
    permission.value = await invoke<Permission>(request ? "request_capture_permission" : "capture_permission");
  });
}
async function refreshDisplays() {
  await operation(async () => {
    clearPreview();
    displays.value = [];
    selected.value = null;
    permission.value = await invoke<Permission>("capture_permission");
    if (permission.value === "required") return;
    displays.value = await invoke<Display[]>("list_displays");
    selected.value = (displays.value.find(d => d.primary) ?? displays.value[0])?.id ?? null;
    if (!displays.value.length) error.value = t("noDisplays");
  });
}
async function capture() {
  if (selected.value === null) return;
  await operation(async () => {
    clearPreview();
    const data = await invoke<ArrayBuffer>("capture_preview", { displayId: selected.value });
    previewUrl.value = URL.createObjectURL(new Blob([data], { type: "image/png" }));
  });
}
function imageLoaded(event: Event) {
  const image = event.target as HTMLImageElement;
  previewSize.value = image.naturalWidth + " × " + image.naturalHeight;
}
function navigate(page: Page) {
  if (navLocked.value || page===active.value) return;
  initialInvitation.value="";initialRole.value="controller";initialPeer.value=null;initialCode.value="";initialMode.value="view";currentSlot.value=0;slotSummary.value=[null,null,null];
  if (active.value === "diagnostics" && page !== "diagnostics") clearPreview();
  error.value = "";
  active.value = page;
}
const pages: { key: Page; label:TextKey; group:"workspace"|"management" }[] = [
  {key:"remote",label:"remote",group:"workspace"},
  {key:"devices",label:"trustTitle",group:"workspace"},
  {key:"history",label:"deviceHistory",group:"workspace"},
  {key:"files",label:"exchangeFile",group:"workspace"},
  {key:"routed",label:"routed",group:"workspace"},
  {key:"lan",label:"workspaceLan",group:"management"},
  {key:"server",label:"server",group:"management"},
  {key:"service",label:"service",group:"management"},
  {key:"diagnostics",label:"diagnostics",group:"management"},
  {key:"preferences",label:"preferences",group:"management"}
];
const pageTitle=computed(()=>t(pages.find(p=>p.key===active.value)?.label??"remote"));
function openRouted(role:"host"|"controller",useInvite=false){
  if(navLocked.value||useInvite&&(!native||!inviteDraft.value.trim()))return;
  navigate("routed");
  initialRole.value=role;
  if(useInvite){initialInvitation.value=inviteDraft.value.trim();inviteDraft.value="";}
}
function reviewDevice(peer:Target){
  if(navLocked.value)return;
  navigate("routed");
  initialPeer.value=peer;
}
function openQuickConnection(){
  if(navLocked.value||!quickCodeValid.value)return;
  const code=normalizeDeviceCode(quickCode.value),mode=quickMode.value;
  navigate("routed");initialCode.value=code;initialMode.value=mode;
  quickCode.value="";
}
function switchSession(event:KeyboardEvent,index:number){
  const next=event.key==="ArrowRight"?(index+1)%3:event.key==="ArrowLeft"?(index+2)%3:event.key==="Home"?0:event.key==="End"?2:null;
  if(next===null)return;
  event.preventDefault();currentSlot.value=next;
  void nextTick(()=>sessionTabs.value?.querySelectorAll<HTMLButtonElement>("[role=tab]")[next]?.focus());
}
</script>

<template>
  <div class="app-shell">
    <aside class="sidebar">
      <header class="brand"><span class="brand-icon" style="background:none;border:0;padding:0;box-shadow:none"><img src="/ex-brand.png" alt="" style="width:100%;height:100%;object-fit:contain;display:block;background:none;border:0;padding:0;box-shadow:none" /></span><div><strong>EX Remote</strong><small>{{ t("development") }}</small></div></header>
      <nav :aria-label="t('workspace')">
        <template v-for="group in (['workspace','management'] as const)" :key="group">
          <div class="nav-group">{{ t(group) }}</div>
          <button v-for="page in pages.filter(p=>p.group===group)" :key="page.key" class="nav-item" :class="{ active: active === page.key }"
            :aria-label="t(page.label)" :title="t(page.label)" :aria-current="active === page.key ? 'page' : undefined" :disabled="navLocked && page.key !== active" @click="navigate(page.key)">
            <WorkspaceIcon :name="page.key"/><span>{{ t(page.label) }}</span>
          </button>
        </template>
      </nav>
      <div class="side-foot"><i class="dot" :class="{live:sessionActive||presenceActive}"></i>{{ t(sessionActive?"workspaceSessionActive":presenceActive?"presenceActive":"unavailable") }}</div>
    </aside>
    <main class="content">
      <header class="topbar"><h1>{{ pageTitle }}</h1><span class="status status-pill"><i class="dot" :class="{live:sessionActive||presenceActive}"></i>{{ t(sessionActive ? "workspaceSessionActive" : presenceActive ? "presenceActive" : "unavailable") }}</span></header>
      <div class="body">
        <template v-if="active === 'remote'">
          <div class="workspace-heading"><h2>{{ t("workspaceWelcome") }}</h2><p class="muted">{{ t("workspaceWelcomeNote") }}</p></div>
          <div class="home-grid">
            <section class="panel home-card lan-panel">
              <div class="feature-icon"><WorkspaceIcon name="host"/></div>
              <h2>{{ t("workspaceReceive") }}</h2>
              <p class="muted">{{ t("workspaceReceiveNote") }}</p>
              <div class="actions"><button class="primary" :disabled="navLocked" @click="openRouted('host')">{{ t("workspacePrepareHost") }}</button></div>
              <button class="quiet-link" :disabled="navLocked" @click="navigate('server')">{{ t("presenceTitle") }} <WorkspaceIcon name="chevron"/></button>
            </section>
            <section class="panel home-card lan-panel">
              <div class="feature-icon"><WorkspaceIcon name="remote"/></div>
              <h2>{{ t("workspaceConnect") }}</h2>
              <form class="quick-connect" @submit.prevent="openQuickConnection">
                <label for="quick-device-code">{{ t("passwordDeviceCode") }}</label>
                <input id="quick-device-code" v-model="quickCode" class="key-input" maxlength="64" autocomplete="off" autocapitalize="none" spellcheck="false" placeholder="abcd-1234-abcd-1234-abcd" :disabled="navLocked" :aria-invalid="quickCode.length>0&&!quickCodeValid" :aria-describedby="quickCode.length>0&&!quickCodeValid?'quick-code-error':'quick-code-hint'"/>
                <p id="quick-code-hint" class="muted">{{ t("quickCodeHint") }}</p>
                <p v-if="quickCode.length>0&&!quickCodeValid" id="quick-code-error" class="error" role="status">{{ t("quickCodeInvalid") }}</p>
                <div class="quick-mode" role="group" :aria-label="t('sessionProfile')"><button v-for="m in (['view','control'] as const)" :key="m" type="button" :aria-pressed="quickMode===m" :class="{selected:quickMode===m}" :disabled="navLocked" @click="quickMode=m">{{ t(m==='view'?'quickView':'quickControl') }}</button></div>
                <button class="primary" type="submit" :disabled="navLocked||!quickCodeValid">{{ t("officialQuickConnect") }} <WorkspaceIcon name="chevron"/></button>
              </form>
              <button class="quiet-link" :disabled="navLocked" @click="openRouted('controller')">{{ t("routedPrepare") }} <WorkspaceIcon name="chevron"/></button>
              <details class="quick-invitation"><summary>{{ t("quickInvitation") }}</summary><div class="quick-connect">
                <label for="quick-invite">{{ t("invitationCode") }}</label>
                <textarea id="quick-invite" v-model="inviteDraft" rows="2" maxlength="2048" autocomplete="off" spellcheck="false"/>
                <button :disabled="navLocked||!native||!inviteDraft.trim()" @click="openRouted('controller',true)">{{ t("workspaceReviewInvite") }}</button>
              </div></details>
            </section>
          </div>
          <section class="panel first-use">
            <h2>{{ t("firstUseTitle") }}</h2><p class="muted">{{ t("firstUseNotice") }}</p>
            <div class="first-use-steps">
              <button :disabled="navLocked" @click="navigate('diagnostics')"><span class="first-use-number">1</span><span><strong>{{ t("readinessTitle") }}</strong><small>{{ t("firstUseCheck") }}</small></span><WorkspaceIcon name="chevron"/></button>
              <button :disabled="navLocked" @click="navigate('server')"><span class="first-use-number">2</span><span><strong>{{ t("server") }}</strong><small>{{ t("firstUseServer") }}</small></span><WorkspaceIcon name="chevron"/></button>
              <button :disabled="navLocked" @click="navigate('lan')"><span class="first-use-number">3</span><span><strong>{{ t("workspaceLan") }}</strong><small>{{ t("firstUseLan") }}</small></span><WorkspaceIcon name="chevron"/></button>
            </div>
          </section>
          <section class="panel quick-links">
            <h2>{{ t("workspaceShortcuts") }}</h2>
            <button v-for="item in pages.filter(p=>['devices','history','files','lan'].includes(p.key))" :key="item.key" class="workspace-link" :disabled="navLocked" @click="navigate(item.key)">
              <WorkspaceIcon :name="item.key"/><span>{{ t(item.label) }}</span><WorkspaceIcon name="chevron"/>
            </button>
          </section>
          <p class="workspace-security muted"><WorkspaceIcon name="shield"/>{{ t("invitationNotice") }}</p>
        </template>
        <template v-else-if="active === 'lan'">
          <LanPanel :t="t" @active="lanActive = $event" />
          <SessionSupport :t="t"/>
        </template>
        <template v-else-if="active === 'devices'||active === 'history'">
          <DeviceWorkspace :key="active" :section="active" :t="t" @active="libraryActive=$event" @server="navigate('server')" @review="reviewDevice"/>
        </template>
        <template v-else-if="active === 'routed'||active === 'files'">
          <div class="session-overview">
            <div class="session-overview-head"><strong>{{ t("sessionTab") }}</strong><span class="muted">{{ t("sessionActiveCount") }}: {{ liveSlots }}/3</span></div>
            <div ref="sessionTabs" class="session-tabs" role="tablist" :aria-label="t('sessionTab')"><button v-for="n in 3" :id="'session-tab-'+n" :key="n" role="tab" :aria-controls="'session-panel-'+n" :class="{primary:currentSlot===n-1}" :aria-selected="currentSlot===n-1" :tabindex="currentSlot===n-1?0:-1" @click="currentSlot=n-1" @keydown="switchSession($event,n-1)"><span class="session-tab-title"><i class="dot" :class="{live:slotSummary[n-1]?.active}"></i>{{ t("sessionTab") }} {{ n }}</span><small class="session-tab-mode">{{ slotSummary[n-1]?t(slotSummary[n-1]!.mode):t("lanIdle") }}</small><small class="session-tab-status">{{ slotSummary[n-1]?t(slotSummary[n-1]!.status):t("lanIdle") }}<span v-if="slotSummary[n-1]?.percent!=null"> · {{ slotSummary[n-1]!.percent }}%</span></small></button></div>
           </div>
          <p class="muted">{{ t("multiSessionNotice") }}</p>
          <SessionSupport :t="t"/>
          <RoutedPanel v-for="n in 3" v-show="currentSlot===n-1" :id="'session-panel-'+n" :key="active+'-'+n" role="tabpanel" :aria-labelledby="'session-tab-'+n" :slot="n-1" :visible="currentSlot===n-1" :t="t" :initial-mode="active==='files'?'file':n===1?initialMode:'view'" :initial-code="n===1?initialCode:''" :initial-role="n===1?initialRole:'controller'" :initial-invitation="n===1?initialInvitation:''" :initial-peer="n===1?initialPeer:null" @active="slotActive[n-1]=$event" @summary="slotSummary[n-1]=$event" />
        </template>
        <template v-else-if="active === 'server'">
          <PresencePanel :t="t" @active="presenceActive = $event" />
          <SessionSupport :t="t"/>
        </template>
        <template v-else-if="active === 'diagnostics'">
          <ReadinessPanel :t="t" :blocked="busy" @active="busy=$event" />
          <RuntimePanel :t="t" :blocked="busy" @active="busy=$event" />
          <SessionSupport :t="t" :blocked="busy"/>
          <section class="panel">
            <h2>{{ t("diagTitle") }}</h2><p>{{ t("diagDescription") }}</p>
            <div class="field">
              <label>{{ t("permission") }}</label><span class="muted">{{ permissionText }}</span>
              <div class="actions">
                <button :disabled="busy" @click="checkPermission()">{{ t("checkPermission") }}</button>
                <button :disabled="busy" @click="checkPermission(true)">{{ t("requestPermission") }}</button>
              </div>
            </div>
            <div class="field">
              <label for="display-select">{{ t("display") }}</label>
              <div class="actions">
                <select id="display-select" v-model="selected" :disabled="busy || displays.length === 0" @change="clearPreview">
                  <option :value="null" disabled>{{ t("select") }}</option>
                  <option v-for="d in displays" :key="d.id" :value="d.id">{{ d.name }} · {{ d.width }} × {{ d.height }}{{ d.primary ? " · " + t("primary") : "" }}</option>
                </select>
                <button :disabled="busy" @click="refreshDisplays">{{ t("refresh") }}</button>
              </div>
              <div class="actions">
                <button class="primary" :disabled="busy || selected === null" @click="capture">{{ busy ? t("busy") : t("capture") }}</button>
                <button :disabled="busy || !previewUrl" @click="clearPreview">{{ t("clear") }}</button>
              </div>
            </div>
            <p v-if="error" class="error" role="alert">{{ t("error") }}: {{ error }}</p>
          </section>
          <section class="panel">
            <header class="preview-head"><h2>{{ t("preview") }}</h2><span class="muted">{{ previewSize }}</span></header>
            <div class="preview">
              <img v-if="previewUrl" :src="previewUrl" :alt="t('preview')" @load="imageLoaded" />
              <span v-else class="muted">{{ t("previewEmpty") }}</span>
            </div>
          </section>
        </template>
        <template v-else-if="active === 'service'">
          <ServicePanel :t="t" @active="serviceActive=$event" />
          <SessionSupport :t="t"/>
        </template>
        <template v-else>
          <section class="panel">
            <div class="preference-row"><label for="language">{{ t("language") }}</label>
              <select id="language" v-model="language"><option value="system">{{ t("system") }}</option><option v-for="choice in localeChoices" :key="choice.id" :value="choice.id">{{ choice.label }}</option></select>
            </div>
            <div class="preference-row"><label for="theme">{{ t("appearance") }}</label>
              <select id="theme" v-model="theme"><option value="system">{{ t("system") }}</option><option value="light">{{ t("light") }}</option><option value="gray">{{ t("workspaceGray") }}</option><option value="dark">{{ t("dark") }}</option><option value="black">{{ t("black") }}</option></select>
            </div>
            <p v-if="translationCoverage.translated!==translationCoverage.total" class="muted">{{ t("localePartial") }} {{ t("localeCoverage") }}: {{ translationCoverage.translated }}/{{ translationCoverage.total }}</p>
            <p class="muted">{{ t("saved") }}</p>
          </section>
          <ProfileLibrary :t="t" :blocked="busy" @active="busy=$event" />
          <UpdatePanel :t="t" :blocked="busy" @active="busy=$event" />
          <OfflineRelease :t="t" :blocked="busy" @active="busy=$event" />
        </template>
      </div>
      <footer class="footer">{{ buildLabel }}<span>{{ t("noRemote") }}</span></footer>
    </main>
  </div>
</template>
