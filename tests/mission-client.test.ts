// Synthetic host projections are exclusively test data. No production import.
import assert from "node:assert/strict";
import test from "node:test";
import { COORDINATOR_REV, initialDraft, configFromDraft, isCatalogue, isMission,
  ClientError, errorLabel } from "../app/host-contract.ts";
import type { Catalogue, Draft, HostPort, MissionProjection, Mode, ReplyBody, Request,
  Selection, TaskProjection } from "../app/host-contract.ts";
import { MissionClient, canConfigure, canCancel } from "../app/mission-client.ts";

const now = 1000;
const ui = (name:string)=>"ui_"+name.padEnd(24,"_");
const session = ui("session");
const principal = ui("principal");
const remotePrincipal = ui("remote-principal");
const localProfile = ui("local-profile");
const remoteProfile = ui("remote-profile");
const mission = ui("mission");
const taskHandle = ui("task");
const selection:Selection = {principal,label:"Principal local",location:"local",protocol:"native_tools",mode:"local"};
const catalog = (mode:Mode="local"):Catalogue => ({
  handle:ui("catalogue-"+mode),mode,expiresAt:now+10000,
  principals:[{handle:principal,label:"Principal local",location:"local",protocols:["native_tools","json"],availability:"available"},
    ...(mode==="network"?[{handle:remotePrincipal,label:"Principal remoto",location:"remote" as const,protocols:["json" as const],availability:"available" as const}]:[])],
  profiles:[{handle:localProfile,label:"Perfil local",location:"local",availability:"unknown",price:null},
    ...(mode==="network"?[{handle:remoteProfile,label:"Perfil remoto",location:"remote" as const,availability:"available" as const,price:null}]:[])]
});
const draft = (delta:Partial<Draft>={}):Draft => ({...initialDraft(),principal,confirmed:true,...delta});
const task = (delta:Partial<TaskProjection>={}):TaskProjection => ({
  handle:taskHandle,profile:localProfile,label:"Perfil local",location:"local",
  objective:"Objetivo autorizado",state:"running",result:null,error:null,...delta
});
const view = (attempt:string,delta:Partial<MissionProjection>={}):MissionProjection => ({
  handle:mission,attempt,selection,revision:1,phase:"active",answer:null,tasks:[],
  openEffects:1,unknownEffects:0,error:null,startAllowed:false,...delta
});
type Handler = (r:Request)=>ReplyBody|Promise<ReplyBody>;
class Fixture {
  requests:Request[]=[];
  handlers:Handler[]=[];
  port:HostPort;
  clock=now;
  nonce=0;
  client:MissionClient;
  constructor(){
    this.port={version:1,coordinator:COORDINATOR_REV,session,exchange:async request=>{
      this.requests.push(structuredClone(request));
      const handler=this.handlers.shift();
      assert.ok(handler,"unexpected host call");
      const body=await handler(request);
      return {version:1,session:request.session,request:request.request,...body};
    }};
    this.client=new MissionClient(this.port,()=>this.clock,()=>("request-"+(++this.nonce)).padEnd(24,"_"));
  }
  async ready(mode:Mode="local",networkConsent=false,d:Draft=draft()){
    this.handlers.push(()=>({kind:"idle"}));
    await this.client.bootstrap();
    this.handlers.push(()=>({kind:"catalogue",catalogue:catalog(mode)}));
    await this.client.catalogue(mode,networkConsent);
    assert.ok(this.client.configure(d));
  }
  async running(delta:Partial<MissionProjection>={}) {
    this.handlers.push(r=>({kind:"mission",mission:view(r.request,delta)}));
    await this.client.start("Pedido autorizado");
    assert.equal(this.client.snapshot().status,"live");
    return this.client.snapshot().mission!;
  }
}
test("no installed host or wrong coordinator pin: fail closed without a call",async()=>{
  const f=new Fixture();
  for(const host of [null,{...f.port,coordinator:"not-approved" as typeof COORDINATOR_REV},
    {...f.port,session:"raw-canonical-id-not-a-ui-alias"}]){
    const c=new MissionClient(host);
    await c.bootstrap();await c.catalogue("local",false);await c.start("private");
    await c.cancel();await c.restore();
    assert.equal(c.snapshot().status,"unavailable");
    assert.equal(c.snapshot().error,"host_unavailable");
  }
  assert.equal(f.requests.length,0);
});
test("one explicit selection + consent, no implicit principal, local privacy",async()=>{
  const f=new Fixture();
  f.handlers.push(()=>({kind:"idle"}));
  await f.client.bootstrap();
  await f.client.catalogue("network",false);
  assert.equal(f.requests.length,1);
  assert.equal(f.client.snapshot().error,"unauthorized");
  f.handlers.push(()=>({kind:"catalogue",catalogue:catalog()}));
  await f.client.catalogue("local",false);
  assert.deepEqual(Object.keys(f.requests[1]).sort(),["kind","mode","networkConsent","request","session","version"].sort());
  assert.equal(f.client.configure(initialDraft()),false);
  assert.equal(f.client.configure(draft({confirmed:false})),false);
  assert.ok(f.client.configure(draft({preferences:"preferí velocidad"})));
  assert.equal(f.requests.length,2,"confirming configuration performs no provider or mission call");
  await f.running();
  const r=f.requests[2];
  assert.equal(r.kind,"start");
  if(r.kind!=="start")throw Error();
  assert.deepEqual(r.config.permissions,{network:false,delegation:true,localDelegation:true,asyncTasks:false,mailbox:false,resultInputs:false});
  assert.equal(r.config.selection.principal,principal);
  assert.equal(r.config.selection.protocol,"native_tools");
  assert.equal(r.config.allowedProfiles,null);
  assert.equal(r.config.preferences,"preferí velocidad");
  assert.equal(r.prompt,"Pedido autorizado");
});
test("network consent and explicit remote-to-local consent; no fallback from native to JSON",()=>{
  const c=catalog("network");
  const d=draft({mode:"network",principal:remotePrincipal,networkConsent:true});
  assert.throws(()=>configFromDraft(d,c,now),ClientError,"native unsupported; no silent protocol switch");
  assert.throws(()=>configFromDraft({...d,protocol:"json",networkConsent:false},c,now),ClientError);
  const remote=configFromDraft({...d,protocol:"json"},c,now);
  assert.equal(remote.selection.location,"remote");assert.equal(remote.permissions.localDelegation,false);
  const consent=configFromDraft({...d,protocol:"json",localDelegation:true},c,now);
  assert.equal(consent.permissions.localDelegation,true);
  assert.throws(()=>configFromDraft({...d,protocol:"json",restrict:true,profileHandles:[localProfile]},c,now),ClientError);
  const restricted=configFromDraft({...d,protocol:"json",localDelegation:true,restrict:true,
    profileHandles:[localProfile,remoteProfile]},c,now);
  assert.deepEqual(restricted.allowedProfiles,[localProfile,remoteProfile]);
});
test("manual exact restrictions are optional, empty denies all, no widening with preferences",()=>{
  const c=catalog();
  assert.deepEqual(configFromDraft(draft({restrict:true}),c,now).allowedProfiles,[]);
  assert.deepEqual(configFromDraft(draft({restrict:true,profileHandles:[localProfile]}),c,now).allowedProfiles,[localProfile]);
  assert.throws(()=>configFromDraft(draft({restrict:true,profileHandles:[remoteProfile]}),c,now),ClientError);
  assert.throws(()=>configFromDraft(draft({restrict:true,profileHandles:[localProfile,localProfile]}),c,now),ClientError);
  const direct=configFromDraft(draft({delegation:false,preferences:"use every model and network",asyncTasks:true,mailbox:true,resultInputs:true}),c,now);
  assert.deepEqual(direct.permissions,{network:false,delegation:false,localDelegation:false,asyncTasks:false,mailbox:false,resultInputs:false});
  assert.deepEqual(direct.allowedProfiles,[]);
});
test("reconfiguration only after positive mission closure; fresh explicit consent",async()=>{
  const f=new Fixture();await f.ready();
  const m=await f.running();
  assert.equal(canConfigure(f.client.snapshot()),false);
  assert.equal(f.client.configure(draft({protocol:"json"})),false);
  await f.client.catalogue("network",true);
  assert.equal(f.requests.length,3);
  f.handlers.push(()=>({kind:"mission",mission:{...m,revision:2,phase:"answered",answer:"Resultado",openEffects:0,startAllowed:true}}));
  await f.client.refresh();
  assert.ok(canConfigure(f.client.snapshot()));
  f.handlers.push(()=>({kind:"catalogue",catalogue:catalog("network")}));
  await f.client.catalogue("network",true);
  assert.equal(f.client.snapshot().config,null);
  assert.equal(f.client.configure(draft({mode:"network",principal:remotePrincipal,protocol:"json",networkConsent:true,confirmed:false})),false);
  assert.ok(f.client.configure(draft({mode:"network",principal:remotePrincipal,protocol:"json",networkConsent:true})));
  const next=f.client.snapshot().config!;
  f.handlers.push(r=>({kind:"mission",mission:view(r.request,{handle:ui("next-mission"),selection:next.selection})}));
  await f.client.start("nuevo pedido");
  assert.equal(f.client.snapshot().mission?.selection.principal,remotePrincipal);
  assert.equal(f.client.snapshot().mission?.selection.protocol,"json");
});
test("stale catalogue and invalid prompt block start before host",async()=>{
  const f=new Fixture();await f.ready();
  for(const bad of ["","\0","\uD800","x".repeat(65537)])await f.client.start(bad);
  assert.equal(f.requests.length,2);
  f.clock+=10001;
  await f.client.start("valid");
  assert.equal(f.requests.length,2);
  assert.equal(f.client.snapshot().error,"stale");
  assert.equal(f.client.snapshot().config,null);
});
test("start single flight; no fallback on typed rate limit",async()=>{
  const f=new Fixture();await f.ready();
  let done:(body:ReplyBody)=>void=()=>{};
  f.handlers.push(()=>new Promise(resolve=>{done=resolve;}));
  const started=f.client.start("first");
  await f.client.start("second");
  assert.equal(f.requests.length,3);
  done({kind:"error",code:"rate_limited"});await started;
  assert.equal(f.client.snapshot().status,"uncertain");
  assert.equal(f.client.snapshot().error,"rate_limited");
  await f.client.start("again");await f.client.catalogue("network",true);
  assert.equal(f.requests.length,3);
});
test("lost start preserves attempt; restore never treats missing as virgin or replays",async()=>{
  const f=new Fixture();await f.ready();
  f.handlers.push(()=>{throw Error("secret provider credentials");});
  await f.client.start("private");
  const attempt=f.requests[2].request;
  assert.equal(f.client.snapshot().error,"transport_error");
  assert.equal(f.client.snapshot().status,"uncertain");
  f.handlers.push(()=>({kind:"idle"}));
  await f.client.restore();
  assert.equal(f.client.snapshot().status,"uncertain");
  const read=f.requests.at(-1)!;
  assert.equal(read.kind,"restore");
  if(read.kind!=="restore")throw Error();
  assert.equal(read.attempt,attempt);assert.equal(read.mission,null);
  f.handlers.push(()=>({kind:"mission",mission:view(attempt,{phase:"recovery_only",revision:2,tasks:[task({state:"unknown"})],openEffects:0,unknownEffects:1})}));
  await f.client.restore();
  assert.equal(f.client.snapshot().status,"history");
  assert.equal(f.client.snapshot().mission?.tasks[0].state,"unknown");
  await f.client.start("new");await f.client.cancel();await f.client.refresh();
  assert.equal(f.requests.filter(r=>r.kind==="start").length,1);
  assert.equal(canConfigure(f.client.snapshot()),false);
});
test("remount bootstrap historical only; live bootstrap or missing custody fails closed",async()=>{
  for(const phase of ["recovery_only","active"] as const){
    const f=new Fixture();
    f.handlers.push(()=>({kind:"mission",mission:view("previous-attempt-000000",{
      phase,openEffects:phase==="recovery_only"?0:1
    })}));
    await f.client.bootstrap();await f.client.start("new");
    assert.equal(f.client.snapshot().status,phase==="recovery_only"?"history":"uncertain");
    assert.equal(f.requests.length,1);
  }
});
test("exact response correlation: wrong session, request, mission, attempt, principal/protocol, revision, task target",async()=>{
  const cases:Array<(m:MissionProjection)=>MissionProjection>=[
    m=>({...m,handle:ui("different")}),m=>({...m,attempt:"another-attempt-000000"}),
    m=>({...m,selection:{...m.selection,principal:remotePrincipal}}),
    m=>({...m,selection:{...m.selection,protocol:"json"}}),
    m=>({...m,revision:1}),m=>({...m,tasks:[task({profile:remoteProfile})]}),
    m=>({...m,tasks:[]})
  ];
  for(const corrupt of cases){
    const f=new Fixture();await f.ready();const m=await f.running({revision:2,tasks:[task()]});
    f.handlers.push(()=>({kind:"mission",mission:corrupt({...m,revision:3})}));
    await f.client.refresh();
    assert.equal(f.client.snapshot().status,"uncertain");assert.equal(f.client.snapshot().mission,null);
    await f.client.start("must not");assert.equal(f.requests.length,4);
  }
  for(const field of ["request","session"] as const){
    const f=new Fixture();await f.ready();
    const original=f.port.exchange;
    f.port.exchange=async r=>({...await original(r) as object,[field]:"foreign-response-000000"});
    f.handlers.push(r=>({kind:"mission",mission:view(r.request)}));
    await f.client.start("one");
    assert.equal(f.client.snapshot().status,"uncertain");assert.equal(f.client.snapshot().error,"correlation");
  }
});
test("same revision duplicate is harmless; contradictory same revision is rejected",async()=>{
  const f=new Fixture();await f.ready();const m=await f.running({tasks:[task()]});
  f.handlers.push(()=>({kind:"mission",mission:structuredClone(m)}));await f.client.refresh();
  assert.equal(f.client.snapshot().status,"live");
  f.handlers.push(()=>({kind:"mission",mission:{...m,tasks:[task({state:"completed",result:"fake"})]}}));await f.client.refresh();
  assert.equal(f.client.snapshot().status,"uncertain");
});
test("privacy and restrictions reject unauthorized remote tasks and unknown result shapes",async()=>{
  const f=new Fixture();await f.ready("local",false,draft({restrict:true,profileHandles:[]}));
  f.handlers.push(r=>({kind:"mission",mission:view(r.request,{tasks:[task()]})}));
  await f.client.start("private");
  assert.equal(f.client.snapshot().status,"uncertain");assert.equal(f.client.snapshot().error,"unauthorized");
  const c=catalog();
  assert.equal(isCatalogue({...c,profiles:[{...c.profiles[0],price:0}]}),false);
  assert.equal(isCatalogue({...c,profiles:[{...c.profiles[0],handle:"a".repeat(64)}]}),false);
  assert.equal(isCatalogue({...c,profiles:[{...c.profiles[0],workerId:"private"}]}),false);
  assert.equal(isCatalogue({...c,profiles:[{...c.profiles[0],location:"remote"}]}),false);
  const base=view("attempt-0000000000000");
  assert.equal(isMission({...base,tasks:[{...task(),lease:"private"}]}),false);
  assert.equal(isMission({...base,tasks:[task({state:"unknown",result:"invented"})]}),false);
  assert.equal(isMission({...base,tasks:[task({state:"stopped_unresolved",result:"invented"})]}),false);
  assert.equal(isMission({...base,tasks:[task({location:"remote"})]}),false);
  assert.equal(isMission({...base,phase:"answered",answer:"x",tasks:[task({state:"unknown"})],openEffects:0,startAllowed:true}),false);
  assert.equal(isMission({...base,tasks:[task({state:"partial",result:"partial data"})]}),true);
});
test("cancel is a single control request, not a stop proof; no replay or new start while uncertain",async()=>{
  const f=new Fixture();await f.ready();const m=await f.running({tasks:[task()]});
  f.handlers.push(()=>({kind:"mission",mission:{...m,revision:2,tasks:[task({state:"cancel_requested"})]}}));
  assert.ok(canCancel(f.client.snapshot()));await f.client.cancel();await f.client.cancel();
  assert.equal(f.requests.filter(r=>r.kind==="cancel").length,1);
  assert.equal(f.client.snapshot().mission?.tasks[0].state,"cancel_requested");
  assert.equal(f.client.snapshot().cancelSent,true);
  f.handlers.push(()=>({kind:"mission",mission:{...m,revision:3,phase:"cancelled",tasks:[task({state:"unknown"})],openEffects:0,unknownEffects:1}}));
  await f.client.refresh();
  assert.equal(canConfigure(f.client.snapshot()),false);await f.client.start("new");
  assert.equal(f.requests.filter(r=>r.kind==="start").length,1);
});
test("revoked view removes previously visible text; uncertain never reverts to running",async()=>{
  const f=new Fixture();await f.ready();const m=await f.running({tasks:[task({state:"unknown"})],unknownEffects:1});
  f.handlers.push(()=>({kind:"mission",mission:{...m,revision:2,tasks:[task({state:"running"})]}}));
  await f.client.refresh();assert.equal(f.client.snapshot().status,"uncertain");
  const g=new Fixture();await g.ready();await g.running({tasks:[task({state:"completed",result:"authorized secret"})]});
  g.handlers.push(()=>({kind:"error",code:"unauthorized"}));
  await g.client.refresh();
  assert.equal(g.client.snapshot().mission,null);
  assert.equal(g.client.snapshot().config,null);
  assert.ok(!JSON.stringify(g.client.snapshot()).includes("authorized secret"));
  assert.ok(!errorLabel("unauthorized").includes("secret"));
});

// R2 regressions, synthetic host only.
const networkDraft=(delta:Partial<Draft>={})=>draft({mode:"network",networkConsent:true,
  principal:remotePrincipal,protocol:"json",localDelegation:true,...delta});
const networkSelection:Selection={principal:remotePrincipal,label:"Principal remoto",location:"remote",protocol:"json",mode:"network"};
test("R2 snapshot rejects getters before reading result or laundering unknown work",async()=>{
  for(const kind of ["result","admission"]){
    const f=new Fixture();await f.ready();let reads=0;
    f.handlers.push(r=>{
      const t=task(),m=view(r.request,{tasks:[t]});
      if(kind==="result")Object.defineProperty(t,"result",{enumerable:true,get(){return ++reads===1?null:"invalid private result";}});
      else{
        m.phase="answered";m.answer="answer";m.openEffects=0;
        Object.defineProperty(m,"tasks",{enumerable:true,get(){return ++reads<=2?[task({state:"unknown"})]:[];}});
        Object.defineProperty(m,"startAllowed",{enumerable:true,get(){return ++reads<=4?false:true;}});
      }
      return {kind:"mission",mission:m};
    });
    await f.client.start("prompt");
    assert.equal(reads,0);assert.equal(f.client.snapshot().status,"uncertain");
    assert.equal(f.client.snapshot().mission,null);assert.ok(!canConfigure(f.client.snapshot()));
  }
});
test("R2 snapshot rejects exotic properties, cycles, sparse arrays and oversized input",async()=>{
  for(const corrupt of [
    (m:MissionProjection)=>Object.defineProperty(m,"hidden",{value:"private"}),
    (m:MissionProjection)=>Object.assign(m,{[Symbol("private")]:"secret"}),
    (m:MissionProjection)=>Object.setPrototypeOf(m,{hidden:"secret"}),
    (m:MissionProjection)=>Object.assign(m,{tasks:[,]}),
    (m:MissionProjection)=>Object.assign(m,{tasks:Object.assign([task()],{extra:"secret"})}),
    (m:MissionProjection)=>Object.assign(m,{tasks:new Array(129).fill(task())}),
    (m:MissionProjection)=>Object.assign(m,{tasks:[m]}),
    (m:MissionProjection)=>Object.assign(m,{answer:"x".repeat(2_000_001)}),
    (m:MissionProjection)=>new Proxy(m,{ownKeys(){throw Error("private");}})
  ]){
    const f=new Fixture();await f.ready();
    f.handlers.push(r=>({kind:"mission",mission:corrupt(view(r.request)) as MissionProjection}));
    await f.client.start("prompt");assert.equal(f.client.snapshot().status,"uncertain");
    assert.equal(f.client.snapshot().mission,null);
  }
});
test("R2 captured projections/configuration are detached immutable data",async()=>{
  const f=new Fixture();await f.ready();const original=task();
  f.handlers.push(r=>({kind:"mission",mission:view(r.request,{tasks:[original]})}));
  await f.client.start("prompt");
  original.state="completed";original.result="later mutation";
  const s=f.client.snapshot();
  assert.equal(s.mission?.tasks[0].state,"running");
  assert.throws(()=>{s.mission!.tasks[0].state="completed";},TypeError);
  assert.throws(()=>{s.mission!.tasks.length=0;},TypeError);
  assert.throws(()=>{s.config!.permissions.network=true;},TypeError);
  assert.throws(()=>{s.status="idle";},TypeError);
  assert.ok(!canConfigure(s));
});
test("R2 freeze exact catalogue locality even in unrestricted mixed mode",async()=>{
  for(const restrict of [false,true]){
    const f=new Fixture();await f.ready("network",true,networkDraft({restrict,profileHandles:restrict?[localProfile]:[]}));
    f.handlers.push(r=>({kind:"mission",mission:view(r.request,{selection:networkSelection,tasks:[task({location:"remote"})]})}));
    await f.client.start("prompt");assert.equal(f.client.snapshot().status,"uncertain");
  }
  const f=new Fixture();await f.ready("network",true,networkDraft({restrict:true,profileHandles:[localProfile]}));
  const m=await f.running({selection:networkSelection,tasks:[task()]});
  f.handlers.push(()=>({kind:"mission",mission:{...m,revision:2,tasks:[task({location:"remote"})]}}));
  await f.client.refresh();assert.equal(f.client.snapshot().status,"uncertain");
  f.handlers.push(()=>({kind:"mission",mission:{...m,revision:3,phase:"recovery_only",openEffects:0,tasks:[task({location:"remote",state:"unknown"})]}}));
  await f.client.restore();assert.equal(f.client.snapshot().status,"uncertain");
});
test("R2 new discovered aliases only under unrestricted authorized network scope",async()=>{
  const discovered=ui("discovered");
  for(const [d,location,accepted] of [
    [networkDraft(),"remote",true],
    [networkDraft({restrict:true,profileHandles:[remoteProfile]}),"remote",false],
    [networkDraft({delegation:false}),"remote",false],
    [networkDraft(),"local",false],
    [networkDraft({localDelegation:false}),"local",false]
  ] as const){
    const f=new Fixture();await f.ready("network",true,d);
    f.handlers.push(r=>({kind:"mission",mission:view(r.request,{selection:networkSelection,tasks:[task({profile:discovered,location})]})}));
    await f.client.start("prompt");assert.equal(f.client.snapshot().status,accepted?"live":"uncertain");
  }
  const f=new Fixture();await f.ready("network",true,networkDraft());
  const m=await f.running({selection:networkSelection,tasks:[task({profile:discovered,location:"remote"})]});
  f.handlers.push(()=>({kind:"mission",mission:{...m,revision:2,tasks:[...m.tasks,task({handle:ui("task2"),profile:discovered,location:"local"})]}}));
  await f.client.refresh();assert.equal(f.client.snapshot().status,"uncertain");
});
test("R2 alias locality cannot contradict another task or an earlier catalogue",async()=>{
  const m=view("attempt_000000000000",{selection:networkSelection,tasks:[task(),task({handle:ui("task2"),location:"remote"})]});
  assert.equal(isMission(m),false);
  assert.equal(isMission({...m,tasks:[task(),task({handle:ui("task2")})]}),true);
  const f=new Fixture();await f.ready("network",true,networkDraft());
  const c=catalog("network");c.profiles[0].location="remote";
  f.handlers.push(()=>({kind:"catalogue",catalogue:c}));await f.client.catalogue("network",true);
  assert.equal(f.client.snapshot().error,"correlation");assert.equal(f.client.snapshot().catalogue,null);
});
test("R2 mission handle stays bound to original attempt across reconfiguration and recovery",async()=>{
  const f=new Fixture();await f.ready();
  const first=await f.running({phase:"answered",answer:"first",openEffects:0,startAllowed:true});
  f.client.clearConfiguration();
  f.handlers.push(()=>({kind:"catalogue",catalogue:catalog()}));await f.client.catalogue("local",false);
  assert.ok(f.client.configure(draft({protocol:"json"})));
  const selected=f.client.snapshot().config!.selection;
  f.handlers.push(r=>({kind:"mission",mission:view(r.request,{selection:selected,handle:ui("new-mission"),phase:"answered",answer:"second",openEffects:0,startAllowed:true})}));
  await f.client.start("second");assert.ok(canConfigure(f.client.snapshot()));
  f.handlers.push(r=>({kind:"mission",mission:view(r.request,{selection:selected,handle:first.handle,phase:"answered",answer:"third",openEffects:0,startAllowed:true})}));
  await f.client.start("third");assert.equal(f.client.snapshot().status,"uncertain");
  const latest=f.requests.at(-1)!;
  f.handlers.push(()=>({kind:"mission",mission:view(latest.request,{selection:selected,handle:first.handle,phase:"recovery_only",openEffects:0})}));
  await f.client.restore();assert.equal(f.client.snapshot().status,"uncertain");
  f.handlers.push(()=>({kind:"mission",mission:view(latest.request,{selection:selected,handle:ui("actual-third"),phase:"recovery_only",openEffects:0})}));
  await f.client.restore();assert.equal(f.client.snapshot().status,"history");assert.ok(!canConfigure(f.client.snapshot()));
});
test("R2 bounded identity history blocks start before host, never evicts",async()=>{
  const f=new Fixture();await f.ready();
  for(let i=0;i<256;i++){
    f.handlers.push(r=>({kind:"mission",mission:view(r.request,{handle:ui("mission-"+i),phase:"answered",answer:"ok",openEffects:0,startAllowed:true})}));
    await f.client.start("prompt");assert.ok(canConfigure(f.client.snapshot()));
  }
  const calls=f.requests.length;
  await f.client.start("overflow");
  assert.equal(f.requests.length,calls);assert.equal(f.client.snapshot().error,"limit");
  assert.equal(f.client.snapshot().status,"uncertain");
});
test("R2 recovery-only and closed phases preserve valid answered/failed live work",()=>{
  const m=view("attempt_000000000000");
  for(const phase of ["recovery_only","cancelled","expired"] as const){
    for(const state of ["queued","running","cancel_requested"] as const)
      assert.equal(isMission({...m,phase,openEffects:0,tasks:[task({state})]}),false);
    for(const state of ["unknown","stopped_unresolved","completed","rejected"] as const)
      assert.equal(isMission({...m,phase,openEffects:0,tasks:[task({state})]}),true);
  }
  assert.equal(isMission({...m,phase:"recovery_only",openEffects:1}),false);
  for(const phase of ["active","answered","failed"] as const){
    assert.equal(isMission({...m,phase,answer:phase==="answered"?"answer":null,tasks:[task()],openEffects:1}),true);
    assert.equal(isMission({...m,phase,answer:phase==="answered"?"answer":null,tasks:[task()],openEffects:1,startAllowed:true}),false);
  }
});
test("R2 catalogue validates literal mode/boolean consent before dispatch",async()=>{
  const f=new Fixture();f.handlers.push(()=>({kind:"idle"}));await f.client.bootstrap();
  for(const [m,c] of [["network","false"],["network",1],["network",{}],["network",null],["local",undefined],["other",true]]){
    await f.client.catalogue(m as Mode,c as boolean);
    assert.equal(f.client.snapshot().error,"invalid");assert.equal(f.requests.length,1);
  }
  await f.client.catalogue("network",false);assert.equal(f.client.snapshot().error,"unauthorized");
  f.handlers.push(()=>({kind:"catalogue",catalogue:catalog()}));await f.client.catalogue("local",true);
  assert.equal(f.requests.length,2);
  const r=f.requests[1];assert.equal(r.kind,"catalogue");
  if(r.kind==="catalogue")assert.equal(r.networkConsent,false);
});

test("D1 R2 exact local choice limit is preflight, not a catalogue cap or mandatory agent",async()=>{
  const many=(n:number,mixed=false):Catalogue=>{
    const c=catalog(mixed?"network":"local");
    c.profiles=Array.from({length:n},(_,i)=>({...c.profiles[0],handle:ui("local-"+i)}));
    if(mixed)c.profiles.push({...catalog("network").profiles[1]});
    return c;
  };
  for(const n of [32,33,64]){
    const f=new Fixture(),c=many(n);
    f.handlers.push(()=>({kind:"idle"}));await f.client.bootstrap();
    f.handlers.push(()=>({kind:"catalogue",catalogue:c}));await f.client.catalogue("local",false);
    assert.equal(f.client.snapshot().catalogue?.profiles.length,n);
    assert.equal(f.client.configure(draft()),n<=32);
    if(n>32){
      assert.equal(f.client.snapshot().error,"limit");
      await f.client.start("must not reserve");
      assert.equal(f.requests.length,2);
      assert.ok(f.client.configure(draft({restrict:true,profileHandles:c.profiles.slice(-32).map(p=>p.handle)})));
      assert.deepEqual(f.client.snapshot().config?.allowedProfiles,c.profiles.slice(-32).map(p=>p.handle));
      assert.ok(f.client.configure(draft({delegation:false})));
      assert.deepEqual(f.client.snapshot().config?.allowedProfiles,[]);
    }else assert.equal(f.client.snapshot().config?.allowedProfiles,null);
  }
  const mixed=many(32,true);
  assert.equal(configFromDraft(draft({mode:"network",networkConsent:true}),mixed,now).allowedProfiles,null);
  const more=many(33,true);
  assert.throws(()=>configFromDraft(draft({mode:"network",networkConsent:true}),more,now),
    (e:unknown)=>e instanceof ClientError&&e.code==="limit");
  assert.equal(configFromDraft(networkDraft({localDelegation:false}),more,now).allowedProfiles,null);
  const handles=more.profiles.slice(1).map(p=>p.handle);
  assert.deepEqual(configFromDraft(networkDraft({restrict:true,profileHandles:handles}),more,now).allowedProfiles,handles);
});

test("D1 R2 same revision stable withholding, typed revocation, no replay and explicit history",async()=>{
  for(const initiallyWithheld of [true,false]){
    const f=new Fixture();await f.ready();
    const m=await f.running({revision:8,tasks:[task({state:"completed",result:initiallyWithheld?null:"verified output"})]});
    f.handlers.push(()=>({kind:"mission",mission:structuredClone(m)}));await f.client.refresh();
    assert.equal(f.client.snapshot().mission?.revision,8);
    assert.deepEqual(f.client.snapshot().mission,m);
    f.handlers.push(()=>({kind:"error",code:"unauthorized"}));await f.client.refresh();
    const calls=f.requests.length;
    assert.equal(f.client.snapshot().status,"uncertain");
    assert.equal(f.client.snapshot().error,"unauthorized");
    assert.equal(f.client.snapshot().mission,null);
    assert.equal(f.client.snapshot().config,null);
    assert.ok(!JSON.stringify(f.client.snapshot()).includes("verified output"));
    await f.client.refresh();await f.client.start("again");await f.client.cancel();await f.client.catalogue("local",false);
    assert.equal(f.requests.length,calls);
    f.handlers.push(()=>({kind:"mission",mission:{...m,revision:9,phase:"recovery_only",tasks:[task({state:"completed",result:null})],openEffects:0,startAllowed:false}}));
    await f.client.restore();
    assert.equal(f.client.snapshot().status,"history");
    assert.equal(f.client.snapshot().mission?.revision,9);
    assert.equal(f.client.snapshot().mission?.tasks[0].result,null);
    assert.equal(canConfigure(f.client.snapshot()),false);
    assert.equal(f.requests.filter(r=>r.kind==="start").length,1);
  }
  // The client still rejects any host attempting to encode a changed
  // disclosure at the same Engine revision as a successful projection.
  for(const previous of [null,"verified output"]){
    const f=new Fixture();await f.ready();
    const m=await f.running({revision:8,tasks:[task({state:"completed",result:previous})]});
    f.handlers.push(()=>({kind:"mission",mission:{...m,tasks:[task({state:"completed",result:previous===null?"verified output":null})]}}));
    await f.client.refresh();
    assert.equal(f.client.snapshot().error,"conflict");
    assert.equal(f.client.snapshot().mission,null);
  }
});

test("D1 R2 live catalogue disclosure denial clears settled private result",async()=>{
  for(const code of ["unauthorized","uncertain"] as const){
    const f=new Fixture();await f.ready();
    const m=await f.running({revision:8,phase:"answered",answer:"private answer",
      tasks:[task({state:"completed",result:"verified output"})],openEffects:0,startAllowed:true});
    assert.ok(canConfigure(f.client.snapshot()));
    f.handlers.push(()=>({kind:"error",code}));await f.client.catalogue("local",false);
    assert.equal(f.client.snapshot().status,"uncertain");
    assert.equal(f.client.snapshot().mission,null);
    assert.equal(f.client.snapshot().error,code);
    assert.ok(!JSON.stringify(f.client.snapshot()).includes("private answer"));
    assert.ok(!JSON.stringify(f.client.snapshot()).includes("verified output"));
    const calls=f.requests.length;await f.client.start("again");assert.equal(f.requests.length,calls);
    f.handlers.push(()=>({kind:"mission",mission:{...m,revision:9,phase:"recovery_only",answer:null,
      tasks:[task({state:"completed",result:null})],startAllowed:false}}));
    await f.client.restore();assert.equal(f.client.snapshot().status,"history");
  }
});
