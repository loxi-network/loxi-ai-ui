// UI-only projection, not AI/Core wire or a provider API. LOXI40 installs a
// trusted host; the browser never handles grants, leases, raw IDs or credentials.
export const COORDINATOR_REV = "78474cff0be33169c3d26cc65ca70f137dca454a";
export const PORT_VERSION = 1;
export type Mode = "local" | "network";
export type Location = "local" | "remote";
export type Protocol = "native_tools" | "json";
export type TaskState = "queued" | "running" | "cancel_requested" | "unknown" |
  "rejected" | "completed" | "partial" | "failed" | "cancelled" | "stopped_unresolved";
export type Phase = "active" | "answered" | "failed" | "cancelled" | "expired" | "recovery_only";
export type ErrorCode = "unauthorized" | "unavailable" | "rate_limited" |
  "invalid_response" | "timeout" | "uncertain" | "unsupported" | "stale" |
  "invalid" | "limit" | "correlation" | "conflict" | "busy" | "recovery_only" |
  "persistence" | "contract" | "host_unavailable" | "transport_error";
export type Availability = "available" | "unavailable" | "unknown";
export interface PrincipalChoice {
  handle: string; label: string; location: Location;
  protocols: Protocol[]; availability: Availability;
}
export interface ProfileChoice {
  handle: string; label: string; location: Location; availability: Availability;
  // Approved AI catalogue has no price contract. Do not infer zero/free.
  price: null;
}
export interface Catalogue {
  handle: string; mode: Mode; expiresAt: number;
  principals: PrincipalChoice[]; profiles: ProfileChoice[];
}
export interface Selection {
  principal: string; label: string; location: Location; protocol: Protocol; mode: Mode;
}
export interface Draft {
  mode: Mode; principal: string; protocol: Protocol; preferences: string;
  delegation: boolean; localDelegation: boolean; restrict: boolean;
  profileHandles: string[]; networkConsent: boolean; asyncTasks: boolean;
  mailbox: boolean; resultInputs: boolean; confirmed: boolean;
}
export const initialDraft = (): Draft => ({
  mode:"local",principal:"",protocol:"native_tools",preferences:"",
  delegation:true,localDelegation:false,restrict:false,profileHandles:[],
  networkConsent:false,asyncTasks:false,mailbox:false,resultInputs:false,confirmed:false
});
export interface Configuration {
  catalogue: string; selection: Selection; preferences: string;
  permissions: {
    network: boolean; delegation: boolean; localDelegation: boolean;
    asyncTasks: boolean; mailbox: boolean; resultInputs: boolean;
  };
  // null = no manual restriction; [] = allow no secondary profiles.
  allowedProfiles: string[] | null;
}
export interface TaskProjection {
  handle: string; profile: string; label: string; location: Location;
  objective: string | null; state: TaskState; result: string | null; error: ErrorCode | null;
}
export interface MissionProjection {
  handle: string; attempt: string; selection: Selection; revision: number;
  phase: Phase; answer: string | null; tasks: TaskProjection[];
  openEffects: number; unknownEffects: number; error: ErrorCode | null;
  startAllowed: boolean;
}
type Command =
  | {kind:"bootstrap"}
  | {kind:"catalogue";mode:Mode;networkConsent:boolean}
  | {kind:"start";config:Configuration;prompt:string}
  | {kind:"inspect";mission:string;attempt:string}
  | {kind:"cancel";mission:string;attempt:string}
  | {kind:"restore";mission:string|null;attempt:string|null};
export type Request = Command & { version:1; session:string; request:string };
export type ReplyBody =
  | {kind:"idle"} // host positively verifies safe start custody; never "not found"
  | {kind:"catalogue";catalogue:Catalogue}
  | {kind:"mission";mission:MissionProjection}
  | {kind:"error";code:ErrorCode};
export type Reply = ReplyBody & {version:1;session:string;request:string};
// Explicit composition root dependency. Not discovered through window/postMessage,
// URL/query params, localStorage, extension events or an untrusted server reply.
// Trusted implementation authenticates owner/session and authorizes all views,
// durably records start intents and consent, and drives the real Coordinator.
export interface HostPort {
  readonly version: 1;
  readonly coordinator: typeof COORDINATOR_REV;
  readonly session: string;
  exchange(request: Request): Promise<unknown>;
}

const tokenPattern = /^[A-Za-z0-9_-]{16,128}$/;
export const token = (x:unknown): x is string => typeof x==="string" && tokenPattern.test(x);
// Namespace UI aliases separately from private canonical IDs. The host still
// has to mint and bind them; the prefix alone is not proof of authorization.
export const uiHandle = (x:unknown):x is string => token(x)&&x.startsWith("ui_");
// Capture data descriptors once, then validate and consume only our own
// immutable tree. In-process HostPort is trusted code, not a JS sandbox:
// Proxy reflection traps cannot be prevented here, but their returned data
// never becomes a live reference or gets re-read after validation.
export function captureData(raw:unknown):unknown {
  let nodes=0, units=0;
  const ancestors=new WeakSet<object>();
  const invalid=():never=>{throw new ClientError("invalid_response");};
  const charge=(length:number)=>{
    units+=length;
    if(units>2_000_000)throw new ClientError("limit");
  };
  function copy(value:unknown,depth:number):unknown {
    if(++nodes>4096||depth>12)throw new ClientError("limit");
    if(value===null||typeof value==="boolean")return value;
    if(typeof value==="number")return Number.isFinite(value)?value:invalid();
    if(typeof value==="string"){charge(value.length);return value;}
    if(typeof value!=="object"||ancestors.has(value))return invalid();
    ancestors.add(value);
    const array=Array.isArray(value);
    const proto=Object.getPrototypeOf(value);
    if(array?proto!==Array.prototype:proto!==Object.prototype&&proto!==null)return invalid();
    const keys=Reflect.ownKeys(value);
    if(keys.length>(array?129:32))throw new ClientError("limit");
    const read=(key:PropertyKey,enumerable=true):unknown=>{
      const d=Object.getOwnPropertyDescriptor(value,key);
      if(!d||!Object.hasOwn(d,"value")||d.enumerable!==enumerable)return invalid();
      return d.value;
    };
    let out:unknown;
    if(array){
      const length=read("length",false);
      if(typeof length!=="number"||!Number.isSafeInteger(length)||length<0||length>128||
        keys.length!==length+1)return invalid();
      const indices=new Set(keys);
      if(!indices.has("length"))return invalid();
      const items:unknown[]=[];
      for(let i=0;i<length;i++){
        if(!indices.has(String(i)))return invalid();
        items.push(copy(read(String(i)),depth+1));
      }
      out=Object.freeze(items);
    }else{
      const fields:Record<string,unknown>=Object.create(null);
      for(const key of keys){
        if(typeof key!=="string"||key==="__proto__"||key==="constructor"||key==="prototype")return invalid();
        charge(key.length);
        fields[key]=copy(read(key),depth+1);
      }
      out=Object.freeze(fields);
    }
    ancestors.delete(value);
    return out;
  }
  try{return copy(raw,0);}
  catch(e){if(e instanceof ClientError)throw e;return invalid();}
}
const record = (x:unknown): x is Record<string,unknown> =>
  x!==null && typeof x==="object" && !Array.isArray(x) &&
  (Object.getPrototypeOf(x)===Object.prototype || Object.getPrototypeOf(x)===null);
const exact = (x:unknown, keys:string[]): x is Record<string,unknown> =>
  record(x) && Object.keys(x).length===keys.length && keys.every(k=>Object.hasOwn(x,k));
const text = (x:unknown,n:number,empty=false): x is string =>
  typeof x==="string" && x.length<=n && !x.includes("\0") &&
  !/[\uD800-\uDFFF]/u.test(x) && (empty || x.trim().length>0);
const safeInt = (x:unknown,max=Number.MAX_SAFE_INTEGER): x is number =>
  typeof x==="number" && Number.isSafeInteger(x) && x>=0 && x<=max;
const oneOf = <T extends string>(x:unknown, values:readonly T[]):x is T =>
  typeof x==="string" && values.includes(x as T);
export const mode = (x:unknown):x is Mode => oneOf(x,["local","network"]);
const location = (x:unknown):x is Location => oneOf(x,["local","remote"]);
const protocol = (x:unknown):x is Protocol => oneOf(x,["native_tools","json"]);
const availability = (x:unknown):x is Availability => oneOf(x,["available","unavailable","unknown"]);
const error = (x:unknown):x is ErrorCode => oneOf(x,[
  "unauthorized","unavailable","rate_limited","invalid_response","timeout","uncertain","unsupported","stale",
  "invalid","limit","correlation","conflict","busy","recovery_only","persistence","contract","host_unavailable","transport_error"]);
const taskState = (x:unknown):x is TaskState => oneOf(x,["queued","running","cancel_requested","unknown",
  "rejected","completed","partial","failed","cancelled","stopped_unresolved"]);
const phase = (x:unknown):x is Phase => oneOf(x,["active","answered","failed","cancelled","expired","recovery_only"]);
const unique = (xs:string[]) => new Set(xs).size===xs.length;
function consistentLocations(items:readonly {handle:string;location:Location}[]):boolean {
  const seen=new Map<string,Location>();
  for(const {handle,location} of items){
    if(seen.has(handle)&&seen.get(handle)!==location)return false;
    seen.set(handle,location);
  }
  return true;
}
const list = <T>(x:unknown,max:number,check:(v:unknown)=>v is T):x is T[] =>
  Array.isArray(x) && x.length<=max && Array.from(x).every(check);
const principalChoice = (x:unknown):x is PrincipalChoice =>
  exact(x,["handle","label","location","protocols","availability"]) &&
  uiHandle(x.handle)&&text(x.label,192)&&location(x.location)&&availability(x.availability)&&
  list(x.protocols,2,protocol)&&x.protocols.length>0&&unique(x.protocols);
const profileChoice = (x:unknown):x is ProfileChoice =>
  exact(x,["handle","label","location","availability","price"]) &&
  uiHandle(x.handle)&&text(x.label,192)&&location(x.location)&&availability(x.availability)&&x.price===null;
export function isCatalogue(x:unknown):x is Catalogue {
  return exact(x,["handle","mode","expiresAt","principals","profiles"]) &&
    uiHandle(x.handle)&&mode(x.mode)&&safeInt(x.expiresAt)&&x.expiresAt>0&&
    list(x.principals,64,principalChoice)&&list(x.profiles,64,profileChoice)&&
    unique(x.principals.map(p=>p.handle))&&unique(x.profiles.map(p=>p.handle))&&
    consistentLocations([...x.principals,...x.profiles])&&
    (x.mode==="network" || [...x.principals,...x.profiles].every(p=>p.location==="local"));
}
export function isSelection(x:unknown):x is Selection {
  return exact(x,["principal","label","location","protocol","mode"])&&
    uiHandle(x.principal)&&text(x.label,192)&&location(x.location)&&protocol(x.protocol)&&mode(x.mode)&&
    (x.mode==="network" || x.location==="local");
}
const success = (s:TaskState) => s==="completed"||s==="partial";
export const terminal = (s:TaskState) => ["rejected","completed","partial","failed","cancelled"].includes(s);
const task = (x:unknown):x is TaskProjection =>
  exact(x,["handle","profile","label","location","objective","state","result","error"])&&
  uiHandle(x.handle)&&uiHandle(x.profile)&&text(x.label,192)&&location(x.location)&&
  (x.objective===null||text(x.objective,2000))&&taskState(x.state)&&
  (x.result===null||(success(x.state)&&text(x.result,65536,true)))&&(x.error===null||error(x.error));
export function isMission(x:unknown):x is MissionProjection {
  return exact(x,["handle","attempt","selection","revision","phase","answer","tasks","openEffects","unknownEffects","error","startAllowed"])&&
    uiHandle(x.handle)&&token(x.attempt)&&isSelection(x.selection)&&safeInt(x.revision)&&x.revision>0&&
    phase(x.phase)&&(x.answer===null||(text(x.answer,65536)&&
      ["answered","cancelled","expired","recovery_only"].includes(x.phase)))&&
    (x.phase!=="answered"||x.answer!==null)&&list(x.tasks,16,task)&&unique(x.tasks.map(t=>t.handle))&&
    consistentLocations([{handle:x.selection.principal,location:x.selection.location},
      ...x.tasks.map(t=>({handle:t.profile,location:t.location}))])&&
    (x.selection.mode==="network"||x.tasks.every(t=>t.location==="local"))&&
    safeInt(x.openEffects,128)&&safeInt(x.unknownEffects,128)&&x.openEffects+x.unknownEffects<=128&&
    // Engine::restore changes every open effect and nonterminal task (except
    // StoppedUnresolved) to Unknown. Answered/Failed live phases may have work.
    (x.phase!=="recovery_only"||x.openEffects===0)&&
    (!["recovery_only","cancelled","expired"].includes(x.phase)||x.tasks.every(t=>
      terminal(t.state)||t.state==="unknown"||t.state==="stopped_unresolved"))&&
    (x.error===null||error(x.error))&&typeof x.startAllowed==="boolean"&&
    (!x.startAllowed||settled(x as unknown as MissionProjection));
}
export function settled(m:MissionProjection):boolean {
  return ["answered","failed","cancelled","expired"].includes(m.phase)&&
    m.openEffects===0&&m.unknownEffects===0&&m.tasks.every(t=>terminal(t.state));
}
export const sameSelection = (a:Selection,b:Selection) =>
  a.principal===b.principal&&a.location===b.location&&a.protocol===b.protocol&&a.mode===b.mode&&a.label===b.label;

// Check structural integrity of the projection, not cryptographic authority.
// The trusted host is the exclusive source of verified runtime evidence.
export function parseReply(input:unknown, request:Request):Reply {
  const raw=captureData(input);
  if (!record(raw)||raw.version!==PORT_VERSION||raw.session!==request.session||raw.request!==request.request)
    throw new ClientError("correlation");
  const header=["version","session","request","kind"];
  switch(raw.kind) {
    case "idle":
      if(exact(raw,header)&&request.kind==="bootstrap")return raw as Reply;
      break;
    case "catalogue":
      if(exact(raw,[...header,"catalogue"])&&request.kind==="catalogue"&&
        isCatalogue(raw.catalogue)&&raw.catalogue.mode===request.mode)return raw as Reply;
      break;
    case "mission":
      if(exact(raw,[...header,"mission"])&&["bootstrap","start","inspect","cancel","restore"].includes(request.kind)&&
        isMission(raw.mission))return raw as Reply;
      break;
    case "error":
      if(exact(raw,[...header,"code"])&&error(raw.code))return raw as Reply;
      break;
  }
  throw new ClientError("invalid_response");
}
export class ClientError extends Error {
  readonly code:ErrorCode;
  constructor(code:ErrorCode){super(code);this.code=code;}
}
export function errorCode(e:unknown):ErrorCode {
  return e instanceof ClientError ? e.code : "transport_error";
}
export function errorLabel(code:ErrorCode):string {
  const labels:Record<ErrorCode,string> = {
    unauthorized:"No hay autorización vigente.",unavailable:"El recurso elegido no está disponible.",
    rate_limited:"El proveedor seleccionado alcanzó su límite.",invalid_response:"Respuesta inválida.",
    timeout:"Venció el plazo; no acredita detención.",uncertain:"No se pudo acreditar el estado de ejecución.",
    unsupported:"La integración necesaria no está disponible.",stale:"La información o autorización venció.",
    invalid:"Solicitud inválida.",limit:"Límite del contrato alcanzado.",correlation:"No coincide la correlación.",
    conflict:"Conflicto con una operación anterior.",busy:"Hay actividad pendiente.",
    recovery_only:"Historial de recuperación; no habilita ejecución.",persistence:"No se acreditó la escritura durable.",
    contract:"El resultado no cumple el contrato.",host_unavailable:"Falta conectar el host autorizado de Loxi.",
    transport_error:"Se perdió la comunicación; el estado no está acreditado."
  };
  return labels[code];
}

export function configFromDraft(d:Draft,c:Catalogue,now:number):Configuration {
  if(!isCatalogue(c)||c.mode!==d.mode||c.expiresAt<=now)throw new ClientError("stale");
  if(!protocol(d.protocol)||!list(d.profileHandles,64,uiHandle)||
    [d.delegation,d.localDelegation,d.restrict,d.networkConsent,d.asyncTasks,d.mailbox,
      d.resultInputs,d.confirmed].some(v=>typeof v!=="boolean"))throw new ClientError("invalid");
  const p=c.principals.find(p=>p.handle===d.principal);
  if(!p||p.availability!=="available"||!p.protocols.includes(d.protocol)||!d.confirmed||
    (d.mode==="network"&&!d.networkConsent)||!text(d.preferences,2000,true))
    throw new ClientError("unauthorized");
  if(d.mode==="local"&&p.location!=="local")throw new ClientError("unauthorized");
  const local=d.delegation&&(p.location==="local"||d.localDelegation);
  const allowed=c.profiles.filter(q=>(q.location==="local"?local:d.mode==="network"&&d.delegation));
  if(d.restrict&&(!unique(d.profileHandles)||d.profileHandles.length>64||
      d.profileHandles.some(id=>!allowed.some(q=>q.handle===id))))throw new ClientError("unauthorized");
  // Pinned MissionSpec allows at most 32 exact local choices, not 32
  // catalogue entries. Never silently truncate the Principal's choices.
  if(allowed.filter(q=>q.location==="local"&&(!d.restrict||d.profileHandles.includes(q.handle))).length>32)
    throw new ClientError("limit");
  return {
    catalogue:c.handle,selection:{principal:p.handle,label:p.label,location:p.location,mode:d.mode,protocol:d.protocol},
    preferences:d.preferences,
    permissions:{network:d.mode==="network",delegation:d.delegation,localDelegation:local,
      asyncTasks:d.delegation&&d.asyncTasks,mailbox:d.delegation&&d.asyncTasks&&d.mailbox,
      resultInputs:d.delegation&&d.resultInputs},
    allowedProfiles:d.delegation?(d.restrict?[...d.profileHandles]:null):[]
  };
}
