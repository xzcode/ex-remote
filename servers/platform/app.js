"use strict";
const $=id=>document.getElementById(id);
let token="", state=null, busy=false;
const message=text=>{$("message").textContent=text;};
async function api(path,body){
  const headers={};
  if(token)headers.Authorization="Bearer "+token;
  if(body!==undefined)headers["Content-Type"]="application/json";
  const response=await fetch("/api/"+path,{method:body===undefined?"GET":"POST",headers,body:body===undefined?undefined:JSON.stringify(body),cache:"no-store"});
  const data=await response.json();
  if(!response.ok){if(response.status===401&&token)reset();throw Error(data.error||"Request failed");}
  return data;
}
function reset(){token="";state=null;$("workspace").hidden=true;$("login").hidden=false;$("logout").hidden=true;$("identity").textContent="";$("node-secret").textContent="";$("node-secret").hidden=true;$("hide-token").hidden=true;$("device-edit").hidden=true;}
function table(target,headers,rows){
  const t=document.createElement("table"),head=t.createTHead(),tr=head.insertRow();
  for(const h of headers){const th=document.createElement("th");th.textContent=h;tr.append(th);}
  const b=t.createTBody();
  for(const row of rows){const r=b.insertRow();for(const value of row){const cell=r.insertCell();if(value instanceof Node)cell.append(value);else cell.textContent=value??"—";}}
  $(target).replaceChildren(t);
}
function action(text,fn){const b=document.createElement("button");b.type="button";b.textContent=text;b.addEventListener("click",()=>run(fn));return b;}
function buttons(...items){const d=document.createElement("div");d.className="actions";d.append(...items);return d;}
function metric(name,value){const d=document.createElement("div"),s=document.createElement("small"),n=document.createElement("strong");s.textContent=name;n.textContent=value;d.append(s,n);return d;}
function options(select,items){const old=select.value;select.replaceChildren(...items.map(x=>{const o=document.createElement("option");o.value=x;o.textContent=x;return o;}));if(items.includes(old))select.value=old;}
function displaySecret(value){$("node-secret").textContent="Copy this one-time node token into a mode-0600 file on the node. It is not stored in browser storage.\n"+value.node_token;$("node-secret").hidden=false;$("hide-token").hidden=false;}
function edit(d){const f=$("device-edit");f.hidden=false;for(const k of ["id","revision","label","owner","node"])f.elements[k].value=d[k];f.elements.enabled.checked=d.enabled;}
async function refresh(){
 state=await api("dashboard");
 const admin=state.role==="admin";
 $("login").hidden=true;$("workspace").hidden=false;$("logout").hidden=false;$("identity").textContent=state.account+" · "+state.role;
 for(const el of document.querySelectorAll(".admin"))if(el.id!=="device-edit")el.hidden=!admin;
 const online=state.nodes.filter(n=>n.state==="reporting"),sum=k=>online.reduce((s,n)=>s+(n.metrics[k]||0),0);
 $("metrics").replaceChildren(metric("Reporting nodes",online.length+" / "+state.nodes.length),metric("Registered connections",sum("registered_connections")),metric("Approved routes",sum("approved_routes")),metric("Managed devices",state.devices.length));
 table("nodes",["Node","Region","Endpoint","Report","Connections","Routes","Actions"],state.nodes.map(n=>[n.name,n.region,n.endpoint,n.state,n.metrics?n.metrics.registered_connections+" / "+n.metrics.capacity:"—",n.metrics?n.metrics.approved_routes:"—",admin?buttons(action("Export allowlist",async()=>{const v=await api("allowlist/export",{node:n.name});const blob=new Blob([v.allowlist],{type:"text/plain"}),url=URL.createObjectURL(blob),a=document.createElement("a");a.href=url;a.download=n.name+"-allowlist.txt";a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);message("Export SHA-256: "+v.sha256+" · Reviewed restart required");}),action("Rotate token",async()=>{if(confirm("Invalidate the old node token?")){displaySecret(await api("node/rotate",{name:n.name}));await refresh();}})):"—"]));
 table("devices",["Label","Device ID","Owner","Node","Desired state","Observed","Actions"],state.devices.map(d=>[d.label,d.id,d.owner,d.node,d.enabled?"Enabled":"Disabled",d.online===null?"Unknown":d.online?"Online":"Offline",admin?action("Edit",()=>edit(d)):"—"]));
 table("accounts",["Account","Role","State","Actions"],state.accounts.map(a=>[a.name,a.role,a.enabled?"Enabled":"Disabled",a.enabled&&a.name!==state.account?action("Disable",async()=>{if(confirm("Disable this operator account and its sessions?")){await api("account/disable",{name:a.name});await refresh();}}):"—"]));
 table("audit",["Time","Actor","Action","Target"],state.audit.map(a=>[new Date(a.at*1000).toLocaleString(),a.actor,a.action,a.target]));
 for(const id of ["device-create","device-edit"]){options($(id).elements.owner,state.accounts.filter(a=>a.enabled).map(a=>a.name));options($(id).elements.node,state.nodes.map(n=>n.name));}
}
async function run(fn,quiet=false){if(busy)return;busy=true;try{if(!quiet)message("");await fn();}catch(e){message(e.message);}finally{busy=false;}}
function form(id,fn){$(id).addEventListener("submit",e=>{e.preventDefault();run(async()=>{const f=e.currentTarget;await fn(Object.fromEntries(new FormData(f)),f);});});}
form("sign-in",async(data,f)=>{try{const login=await api("login",data);token=login.token;await refresh();}finally{f.elements.password.value="";}});
form("node-create",async(data,f)=>{displaySecret(await api("node/create",data));f.reset();await refresh();});
form("device-create",async(data,f)=>{await api("device/create",data);f.reset();await refresh();message("Device enrollment staged; apply reviewed allowlist separately.");});
form("device-edit",async(data,f)=>{data.revision=Number(data.revision);data.enabled=f.elements.enabled.checked;await api("device/update",data);f.hidden=true;await refresh();message("Change staged; no active grant or service configuration modified.");});
form("account-create",async(data,f)=>{try{await api("account/create",data);f.reset();await refresh();}finally{f.elements.password.value="";}});
$("cancel-edit").onclick=()=>$("device-edit").hidden=true;
$("refresh").onclick=()=>run(refresh);
$("hide-token").onclick=()=>{$("node-secret").textContent="";$("node-secret").hidden=true;$("hide-token").hidden=true;};
setInterval(()=>{if(token&&!busy&&!document.hidden&&$("device-edit").hidden)run(refresh,true);},5000);
$("logout").onclick=()=>run(async()=>{try{await api("logout",{});}finally{reset();}});
reset();
