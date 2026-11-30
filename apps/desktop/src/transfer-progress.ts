// Local projection of the existing native snapshot; no new transfer protocol.
export type TransferSnapshot = {
    profile:string; stage:string; active:boolean;
    transfer_done?:number|null; transfer_total?:number|null;
    transfer_verified?:boolean; transfer_paused?:boolean;
    resume_offset?:number|null; checkpoint_saved?:number|null;
};
export type TransferPhase = "waiting"|"moving"|"paused"|"verifying"|"verified"|"failed"|"canceled"|"ended"|"stopping";
export type TransferSample = {profile:string;total:number;done:number;at:number;rate:number|null};
export function transferProgress(s:TransferSnapshot){
    const total=s.transfer_total,done=s.transfer_done;
    const known=typeof total==="number"&&typeof done==="number"&&Number.isSafeInteger(total)&&Number.isSafeInteger(done)&&total>=0&&done>=0&&done<=total;
    const bytes=known?done:null,size=known?total:null;
    const percent=known?(total===0?(s.transfer_verified?100:0):Math.floor(done*100/total)):null;
    const phase:TransferPhase=s.stage==="failed"?"failed":s.stage==="canceled"?"canceled":s.transfer_verified?"verified":!s.active?"ended":s.stage==="stopping"?"stopping":s.transfer_paused?"paused":known&&done===total?"verifying":known&&s.stage==="connected"?"moving":"waiting";
    return {done:bytes,total:size,percent,phase};
}
export function sampleTransfer(previous:TransferSample|null,s:TransferSnapshot,now:number):TransferSample|null{
    const p=transferProgress(s);
    if(!Number.isFinite(now)||p.phase!=="moving"||p.done===null||p.total===null||p.total===0)return null;
    const baseline={profile:s.profile,total:p.total,done:p.done,at:now,rate:null};
    if(!previous||previous.profile!==s.profile||previous.total!==p.total||p.done<previous.done||now<previous.at)return baseline;
    const dt=now-previous.at;
    if(dt>2500)return baseline;
    if(p.done===previous.done||dt<200)return previous;
    return {...baseline,rate:(p.done-previous.done)*1000/dt};
}
export function transferEta(s:TransferSnapshot,sample:TransferSample|null):number|null{
    const p=transferProgress(s),rate=sample?.rate;
    if(p.phase!=="moving"||p.done===null||p.total===null||!sample||sample.profile!==s.profile||sample.total!==p.total||sample.done>p.done||typeof rate!=="number"||!Number.isFinite(rate)||rate<=0)return null;
    const seconds=Math.ceil((p.total-p.done)/rate);
    return Number.isSafeInteger(seconds)&&seconds<=86400?seconds:null;
}
