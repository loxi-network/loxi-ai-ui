import { COORDINATOR_REV, PORT_VERSION, ClientError, configFromDraft, errorCode,
  parseReply, sameSelection, settled, terminal, token, uiHandle, mode, captureData } from "./host-contract.ts";
import type { Catalogue, Configuration, Draft, ErrorCode, HostPort, MissionProjection,
  Mode, Location, Reply, Request, Selection, TaskProjection } from "./host-contract.ts";

export type ClientStatus = "unavailable" | "uninitialized" | "idle" | "live" | "uncertain" | "history";
export interface ClientState {
  status: ClientStatus; busy: Request["kind"] | null; error: ErrorCode | null;
  catalogue: Catalogue | null; config: Configuration | null;
  mission: MissionProjection | null; cancelSent: boolean;
}
type Command = Request extends infer R ? R extends Request ? Omit<R,"version"|"session"|"request"> : never : never;
type Correlation = {
  attempt: string; handle: string | null; selection: Selection;
  revision: number; phase: MissionProjection["phase"]|null;
  tasks: Pick<TaskProjection,"handle"|"profile"|"location"|"state">[];
};
const MAX_MISSION_BINDINGS=256;
const MAX_ALIAS_BINDINGS=4096;
function stable(value:unknown):string {
  if(Array.isArray(value))return "["+value.map(stable).join(",")+"]";
  if(value!==null&&typeof value==="object"){
    const obj=value as Record<string,unknown>;
    return "{"+Object.keys(obj).sort().map(k=>JSON.stringify(k)+":"+stable(obj[k])).join(",")+"}";
  }
  return JSON.stringify(value);
}
export const canConfigure = (s:ClientState) => !s.busy &&
  (s.status==="idle" || (s.status==="live"&&s.mission!==null&&s.mission.startAllowed&&settled(s.mission)));
export const canCancel = (s:ClientState) => !s.busy&&!s.cancelSent&&s.status==="live"&&s.mission!==null&&!settled(s.mission);

export class MissionClient {
  private state:ClientState;
  private readonly listeners=new Set<()=>void>();
  private readonly host:HostPort|null;
  private readonly session:string|null;
  private readonly seenRequests=new Set<string>();
  // Session-lifetime, no eviction or reset when configuration changes.
  private readonly missionAttempts=new Map<string,string>();
  private readonly attemptMissions=new Map<string,string>();
  private aliasLocations=new Map<string,Location>();
  private activeProfileLocations:ReadonlyMap<string,Location>|null=null;
  private correlation:Correlation|null=null;
  private activeConfig:Configuration|null=null;
  private readonly clock:()=>number;
  private readonly nonce:()=>string;
  constructor(host:HostPort|null,clock=()=>Date.now(),nonce:()=>string=()=>globalThis.crypto.randomUUID()) {
    this.clock=clock;this.nonce=nonce;
    this.host=host&&host.version===PORT_VERSION&&host.coordinator===COORDINATOR_REV&&uiHandle(host.session)&&
      typeof host.exchange==="function"?host:null;
    this.session=this.host?.session??null;
    this.state=Object.freeze({status:this.host?"uninitialized":"unavailable",busy:null,
      error:this.host?null:"host_unavailable",catalogue:null,config:null,mission:null,cancelSent:false});
  }
  snapshot=():ClientState=>this.state;
  subscribe=(listener:()=>void)=>{this.listeners.add(listener);return()=>{this.listeners.delete(listener);};};
  private set(change:Partial<ClientState>){
    this.state=Object.freeze({...this.state,...change});
    for(const fn of this.listeners)fn();
  }
  private request(command:Command):Request {
    if(!this.host||!this.session||this.host.session!==this.session||this.host.coordinator!==COORDINATOR_REV||
      this.host.version!==PORT_VERSION)throw new ClientError("host_unavailable");
    const id=this.nonce();
    if(!token(id)||this.seenRequests.has(id)||this.seenRequests.size>=4096)throw new ClientError("correlation");
    this.seenRequests.add(id);
    return {...command,version:PORT_VERSION,session:this.session,request:id} as Request;
  }
  private async exchange(request:Request):Promise<Reply> {
    // Exactly one invocation. No automatic fetch, retry, provider switch,
    // alternate transport, AbortController-as-stop or local execution fallback.
    const raw=await this.host!.exchange(structuredClone(request));
    if(this.host!.session!==this.session||this.host!.coordinator!==COORDINATOR_REV||
      this.host!.version!==PORT_VERSION)throw new ClientError("correlation");
    const reply=parseReply(raw,request);
    if(reply.kind==="error")throw new ClientError(reply.code);
    return reply;
  }
  private uncertain(e:unknown){
    // Preserve correlation, not stale private result text in the visible UI.
    this.set({status:"uncertain",busy:null,error:errorCode(e),mission:null,catalogue:null,config:null});
  }
  private extendLocations(items:readonly {handle:string;location:Location}[]):Map<string,Location>{
    const next=new Map(this.aliasLocations);
    for(const {handle,location} of items){
      const previous=next.get(handle);
      if(previous!==undefined&&previous!==location)throw new ClientError("correlation");
      if(previous===undefined&&next.size>=MAX_ALIAS_BINDINGS)throw new ClientError("limit");
      next.set(handle,location);
    }
    return next;
  }
  private accept(m:MissionProjection, historical:boolean){
    const prior=this.correlation;
    const visible=this.state.mission;
    if(historical !== (m.phase==="recovery_only"))throw new ClientError("correlation");
    const boundAttempt=this.missionAttempts.get(m.handle);
    const boundMission=this.attemptMissions.get(m.attempt);
    if((boundAttempt!==undefined&&boundAttempt!==m.attempt)||
      (boundMission!==undefined&&boundMission!==m.handle))throw new ClientError("correlation");
    if(boundAttempt===undefined&&this.missionAttempts.size>=MAX_MISSION_BINDINGS)
      throw new ClientError("limit");
    if(prior){
      if(m.attempt!==prior.attempt||(prior.handle!==null&&m.handle!==prior.handle)||
        !sameSelection(m.selection,prior.selection)||m.revision<prior.revision||
        (historical&&prior.revision>0&&m.revision<=prior.revision))
        throw new ClientError("correlation");
      if(visible&&m.revision===prior.revision&&stable(m)!==stable(visible))throw new ClientError("conflict");
      if(!historical&&prior.phase!==null&&prior.phase!=="active"&&m.phase!==prior.phase&&
        !(prior.phase==="answered"&&m.phase==="cancelled")&&
        !(prior.phase==="failed"&&["cancelled","expired"].includes(m.phase)))
        throw new ClientError("correlation");
      if(visible?.answer&&m.answer!==null&&m.answer!==visible.answer)throw new ClientError("correlation");
      for(const old of prior.tasks){
        const next=m.tasks.find(t=>t.handle===old.handle);
        if(!next||next.profile!==old.profile||next.location!==old.location||
          ((terminal(old.state)||old.state==="stopped_unresolved")&&next.state!==old.state)||
          (old.state==="running"&&next.state==="queued")||
          ((old.state==="unknown"||old.state==="cancel_requested")&&["queued","running"].includes(next.state)))
          throw new ClientError("correlation");
        const previous=visible?.tasks.find(t=>t.handle===old.handle);
        if(previous&&((previous.objective!==null&&next.objective!==null&&previous.objective!==next.objective)||
          (previous.result!==null&&next.result!==null&&previous.result!==next.result)))
          throw new ClientError("correlation");
      }
    }
    const c=this.activeConfig;
    if(c&&(!sameSelection(c.selection,m.selection)||
      m.tasks.some(t=>!c.permissions.delegation||(t.location==="local"&&!c.permissions.localDelegation)||
        (t.location==="remote"&&!c.permissions.network)||
        (c.allowedProfiles!==null&&!c.allowedProfiles.includes(t.profile))||
        (this.activeProfileLocations?.has(t.profile)
          ?this.activeProfileLocations.get(t.profile)!==t.location
          :c.allowedProfiles!==null||t.location==="local"))))
      throw new ClientError("unauthorized");
    const locations=this.extendLocations([{handle:m.selection.principal,location:m.selection.location},
      ...m.tasks.map(t=>({handle:t.profile,location:t.location}))]);
    // Commit identity metadata only after all validation succeeds.
    this.aliasLocations=locations;
    this.missionAttempts.set(m.handle,m.attempt);
    this.attemptMissions.set(m.attempt,m.handle);
    this.correlation={attempt:m.attempt,handle:m.handle,selection:structuredClone(m.selection),revision:m.revision,phase:m.phase,
      tasks:m.tasks.map(({handle,profile,location,state})=>({handle,profile,location,state}))};
    this.set({status:historical?"history":"live",mission:m,error:m.error,busy:null});
  }
  async bootstrap():Promise<void>{
    if(this.state.status!=="uninitialized"||this.state.busy)return;
    this.set({busy:"bootstrap",error:null});
    try{
      const r=await this.exchange(this.request({kind:"bootstrap"}));
      if(r.kind==="idle")this.set({status:"idle",busy:null});
      else if(r.kind==="mission")this.accept(r.mission,true);
      else throw new ClientError("correlation");
    }catch(e){this.uncertain(e);}
  }
  async catalogue(selectedMode:Mode,networkConsent:boolean):Promise<void>{
    if(!canConfigure(this.state))return;
    this.set({catalogue:null,config:null,error:null});
    if(!mode(selectedMode)||typeof networkConsent!=="boolean"){this.set({error:"invalid"});return;}
    if(selectedMode==="network"&&!networkConsent){this.set({error:"unauthorized"});return;}
    this.set({busy:"catalogue"});
    try{
      const r=await this.exchange(this.request({kind:"catalogue",mode:selectedMode,networkConsent:selectedMode==="network"&&networkConsent}));
      if(r.kind!=="catalogue"||r.catalogue.expiresAt<=this.clock())throw new ClientError("stale");
      this.aliasLocations=this.extendLocations([...r.catalogue.principals,...r.catalogue.profiles]);
      this.set({catalogue:r.catalogue,busy:null,error:null});
    }catch(e){
      // Native catalogue may revalidate the current settled mission's
      // disclosure before allowing reconfiguration. Never retain old
      // private results after a failed live authorization/transport.
      if(this.state.status==="live")this.uncertain(e);
      else this.set({catalogue:null,config:null,busy:null,error:errorCode(e)});
    }
  }
  clearConfiguration():void {
    if(canConfigure(this.state))this.set({config:null,catalogue:null,error:null});
  }
  configure(draft:Draft):boolean {
    if(!canConfigure(this.state)||!this.state.catalogue)return false;
    try{
      const config=configFromDraft(captureData(draft) as Draft,this.state.catalogue,this.clock());
      this.set({config:captureData(config) as Configuration,error:null});
      return true;
    }catch(e){this.set({config:null,error:errorCode(e)});return false;}
  }
  async start(prompt:string):Promise<void>{
    if(!canConfigure(this.state)||!this.state.config||!this.state.catalogue)return;
    if(typeof prompt!=="string"||!prompt.trim()||prompt.length>65536||prompt.includes("\0")||/[\uD800-\uDFFF]/u.test(prompt)){
      this.set({error:"invalid"});return;
    }
    if(this.state.catalogue.expiresAt<=this.clock()){
      this.set({config:null,catalogue:null,error:"stale"});return;
    }
    if(this.missionAttempts.size>=MAX_MISSION_BINDINGS){this.uncertain(new ClientError("limit"));return;}
    // Freeze the selected consent for this mission. Reconfiguration only
    // after a positively settled mission, never modifies its permissions.
    const config=structuredClone(this.state.config);
    const profiles=new Map(this.state.catalogue.profiles.map(p=>[p.handle,p.location]));
    this.set({busy:"start",mission:null,error:null,cancelSent:false});
    try{
      const request=this.request({kind:"start",config,prompt});
      this.activeConfig=config;
      this.activeProfileLocations=profiles;
      this.correlation={attempt:request.request,handle:null,selection:config.selection,revision:0,phase:null,tasks:[]};
      const r=await this.exchange(request);
      if(r.kind!=="mission")throw new ClientError("correlation");
      this.accept(r.mission,false);
    }catch(e){this.uncertain(e);}
  }
  async refresh():Promise<void>{
    if(this.state.busy||this.state.status!=="live"||!this.correlation?.handle)return;
    this.set({busy:"inspect",error:null});
    try{
      const r=await this.exchange(this.request({kind:"inspect",mission:this.correlation.handle,attempt:this.correlation.attempt}));
      if(r.kind!=="mission")throw new ClientError("correlation");
      this.accept(r.mission,false);
    }catch(e){this.uncertain(e);}
  }
  async cancel():Promise<void>{
    if(!canCancel(this.state)||!this.correlation?.handle)return;
    this.set({busy:"cancel",cancelSent:true,error:null});
    try{
      const r=await this.exchange(this.request({kind:"cancel",mission:this.correlation.handle,attempt:this.correlation.attempt}));
      if(r.kind!=="mission")throw new ClientError("correlation");
      this.accept(r.mission,false);
    }catch(e){this.uncertain(e);}
  }
  async restore():Promise<void>{
    if(this.state.busy||this.state.status!=="uncertain")return;
    this.set({busy:"restore",error:null});
    try{
      const r=await this.exchange(this.request({kind:"restore",mission:this.correlation?.handle??null,
        attempt:this.correlation?.attempt??null}));
      if(r.kind!=="mission")throw new ClientError("correlation");
      this.accept(r.mission,true);
    }catch(e){this.uncertain(e);}
  }
}
