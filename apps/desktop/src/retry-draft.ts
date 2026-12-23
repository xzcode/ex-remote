// In-memory, non-secret retry identity. Never stores a password or grant.
export type RetryDraft = Readonly<{
  code:string; url:string; serverId:string; caPath:string;
  role:string; mode:string; passwordMode:boolean; official:boolean;
  relay:boolean; quality:string; extended:boolean; persistent:boolean;
}>;
export function captureRetryDraft(value:RetryDraft):RetryDraft|null {
  if(value.role!=="controller"||!value.passwordMode||
    !["view","control"].includes(value.mode)||!/^[a-f0-9]{20}$/.test(value.code)||
    !/^[a-f0-9]{64}$/.test(value.serverId)||!value.url)return null;
  // Explicit projection: ignore any additional caller fields, including secrets.
  const {code,url,serverId,caPath,role,mode,passwordMode,official,relay,quality,extended,persistent}=value;
  return {code,url,serverId,caPath,role,mode,passwordMode,official,relay,quality,extended,persistent};
}
export function retryDeviceCode(previous:RetryDraft|null,current:RetryDraft):string|null{
  const fresh=captureRetryDraft(current);
  if(!previous||!fresh)return null;
  return (Object.keys(fresh) as (keyof RetryDraft)[]).every(k=>previous[k]===fresh[k])?fresh.code:null;
}
