"use client";
import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import type { FormEvent, ReactNode } from "react";
import { MissionClient, canCancel, canConfigure } from "./mission-client";
import type { ClientState } from "./mission-client";
import { errorLabel, initialDraft, settled } from "./host-contract";
import type { Draft, HostPort, MissionProjection, TaskState } from "./host-contract";

const stateLabel:Record<TaskState,string> = {
  queued:"En cola",running:"En ejecución",cancel_requested:"Cancelación solicitada",
  unknown:"Estado incierto",rejected:"Rechazada",completed:"Completada",partial:"Parcial",
  failed:"Falló",cancelled:"Cancelada con evidencia",stopped_unresolved:"Detenida; resultado no resuelto"
};
const phaseLabel:Record<MissionProjection["phase"],string> = {
  active:"En curso",answered:"Respuesta del Principal",failed:"Falló",
  cancelled:"Misión cancelada",expired:"Plazo vencido",recovery_only:"Historial · solo recuperación"
};
const locationLabel = (location:"local"|"remote")=>location==="local"?"Local":"Red";
const availableLabel = (value:"available"|"unavailable"|"unknown") =>
  value==="available"?"Disponibilidad informada":value==="unavailable"?"No disponible":"Disponibilidad desconocida";

function Check({checked,onChange,disabled,children}:{checked:boolean;onChange:(v:boolean)=>void;disabled?:boolean;children:ReactNode}){
  return <label className="check"><input type="checkbox" checked={checked} disabled={disabled}
    onChange={e=>onChange(e.target.checked)}/><span>{children}</span></label>;
}
function ConfigurationDialog({client,state,close}:{client:MissionClient;state:ClientState;close:()=>void}){
  const ref=useRef<HTMLDialogElement>(null);
  const saved=state.config;
  const [draft,setDraft]=useState<Draft>(()=>saved?{
    mode:saved.selection.mode,principal:saved.selection.principal,protocol:saved.selection.protocol,
    preferences:saved.preferences,delegation:saved.permissions.delegation,
    localDelegation:saved.selection.location==="remote"&&saved.permissions.localDelegation,
    restrict:saved.allowedProfiles!==null&&saved.permissions.delegation,
    profileHandles:saved.allowedProfiles??[],networkConsent:saved.permissions.network,
    asyncTasks:saved.permissions.asyncTasks,mailbox:saved.permissions.mailbox,
    resultInputs:saved.permissions.resultInputs,confirmed:false
  }:initialDraft());
  const busy=state.busy!==null;
  const usable=canConfigure(state);
  const catalogue=state.catalogue?.mode===draft.mode?state.catalogue:null;
  const selected=catalogue?.principals.find(p=>p.handle===draft.principal);
  const change=(delta:Partial<Draft>)=>setDraft(d=>({...d,...delta,confirmed:false}));
  useEffect(()=>{
    const el=ref.current;
    if(el&&!el.open)el.showModal();
    return()=>{if(el?.open)el.close();};
  },[]);
  function chooseMode(mode:Draft["mode"]){
    if(mode===draft.mode)return;
    client.clearConfiguration();
    change({mode,principal:"",networkConsent:false,localDelegation:false,profileHandles:[]});
  }
  function load(){
    change({principal:"",profileHandles:[],localDelegation:false});
    void client.catalogue(draft.mode,draft.networkConsent);
  }
  function submit(e:FormEvent){
    e.preventDefault();
    if(client.configure(draft))close();
  }
  const allowedChoices=catalogue?.profiles.filter(p=>draft.delegation&&
    (p.location==="remote"?draft.mode==="network":selected?.location==="local"||draft.localDelegation))??[];
  const tooManyLocal=allowedChoices.filter(p=>p.location==="local"&&
    (!draft.restrict||draft.profileHandles.includes(p.handle))).length>32;
  return <dialog ref={ref} className="configuration" aria-labelledby="configuration-title"
      onCancel={e=>{e.preventDefault();if(!busy)close();}}>
    <form onSubmit={submit}>
      <div className="dialog-heading"><div><span className="eyebrow">Configuración de ejecución</span>
        <h2 id="configuration-title">Elegí tu Principal</h2>
        <p>El Principal decide si necesita otros agentes y cuáles utilizar.</p></div>
        <button type="button" className="quiet" disabled={busy} onClick={close} aria-label="Cerrar configuración">Cerrar</button>
      </div>
      <fieldset disabled={busy||!usable}>
        <legend>¿Dónde puede trabajar?</legend>
        <div className="mode-grid">
          <label className={draft.mode==="local"?"mode selected":"mode"}>
            <input type="radio" name="mode" checked={draft.mode==="local"} onChange={()=>chooseMode("local")}/>
            <b>Local privado</b><span>Sin acceso a red, sin publicar modelos.</span>
          </label>
          <label className={draft.mode==="network"?"mode selected":"mode"}>
            <input type="radio" name="mode" checked={draft.mode==="network"} onChange={()=>chooseMode("network")}/>
            <b>Red Loxi</b><span>Permite un Principal remoto o delegación en red.</span>
          </label>
        </div>
        {draft.mode==="network"&&<div className="notice"><Check checked={draft.networkConsent}
          onChange={v=>{client.clearConfiguration();change({networkConsent:v,principal:"",profileHandles:[],localDelegation:false});}}>
          Acepto que el Principal remoto reciba el pedido y las preferencias, y que participantes de la red puedan leer las subtareas autorizadas.
          No incluir secretos ni información confidencial.
        </Check></div>}
        <div className="field">
          <label htmlFor="principal">Principal</label>
          <div className="inline"><select id="principal" value={draft.principal} onChange={e=>change({
            principal:e.target.value,localDelegation:false,profileHandles:[]
          })}>
            <option value="">Seleccioná un Principal</option>
            {catalogue?.principals.map(p=><option key={p.handle} value={p.handle}
              disabled={p.availability!=="available"}>{p.label} · {locationLabel(p.location)} · {availableLabel(p.availability)}</option>)}
          </select><button type="button" className="quiet" disabled={draft.mode==="network"&&!draft.networkConsent} onClick={load}>
            {catalogue?"Actualizar opciones":"Consultar opciones"}</button></div>
          {!catalogue&&<small>Solo se muestran opciones entregadas por el host autorizado.</small>}
          {catalogue&&catalogue.principals.length===0&&<small>El host no informó Principales autorizados.</small>}
        </div>
        <div className="field"><label htmlFor="protocol">Protocolo</label>
          <select id="protocol" value={draft.protocol} onChange={e=>change({protocol:e.target.value as Draft["protocol"]})}>
            <option value="native_tools">Herramientas nativas (predeterminado)</option>
            <option value="json">JSON explícito</option>
          </select>
          {selected&&!selected.protocols.includes(draft.protocol)&&<small role="status">El Principal elegido no informó soporte para este protocolo. Elegí explícitamente una opción compatible.</small>}
        </div>
        <div className="field"><label htmlFor="preferences">¿Cómo preferís que trabaje el Principal?</label>
          <textarea id="preferences" maxLength={2000} rows={3} value={draft.preferences} onChange={e=>change({preferences:e.target.value})}
            placeholder="Ej.: priorizá rapidez, usá modelos de código para programar o evitá delegar si no hace falta."/>
          <small>Las preferencias orientan al Principal; no amplían los permisos.</small>
        </div>
        <Check checked={draft.delegation} onChange={v=>change({delegation:v,localDelegation:false,profileHandles:[],restrict:v&&draft.restrict})}>
          Permitir delegación automática por decisión del Principal
        </Check>
        {draft.delegation&&selected?.location==="remote"&&<Check checked={draft.localDelegation}
          onChange={v=>change({localDelegation:v,profileHandles:[]})}>
          Permitir tareas a agentes locales y devolver sus resultados al Principal remoto. No publica modelos.
        </Check>}
        {tooManyLocal&&<p className="notice" role="status">Esta configuración permite más de 32 perfiles locales por misión. Podés limitar los perfiles permitidos o desactivar la delegación; no hace falta elegir un agente específico.</p>}
        {draft.delegation&&<details className="advanced"><summary>Restricciones opcionales</summary>
          <Check checked={draft.restrict} onChange={v=>change({restrict:v,profileHandles:[]})}>Limitar perfiles secundarios</Check>
          {draft.restrict&&<div className="profiles">
            <small>Elegí perfiles permitidos, no un agente obligatorio. Una lista vacía excluye todos los secundarios.</small>
            {allowedChoices.map((p,i)=><Check key={p.handle} checked={draft.profileHandles.includes(p.handle)}
              onChange={v=>change({profileHandles:v?[...draft.profileHandles,p.handle]:draft.profileHandles.filter(h=>h!==p.handle)})}>
              Perfil {i+1}: {p.label} · {locationLabel(p.location)} · {availableLabel(p.availability)} · Precio desconocido
            </Check>)}
            {!allowedChoices.length&&<small>No hay perfiles autorizados informados.</small>}
          </div>}
          <Check checked={draft.asyncTasks} onChange={v=>change({asyncTasks:v,mailbox:v&&draft.mailbox})}>Permitir tareas asíncronas</Check>
          {draft.asyncTasks&&<Check checked={draft.mailbox} onChange={v=>change({mailbox:v})}>Permitir instrucciones adicionales durante una tarea</Check>}
          <Check checked={draft.resultInputs} onChange={v=>change({resultInputs:v})}>Permitir que el Principal seleccione resultados previos como entrada de otras tareas</Check>
        </details>}
        <Check checked={draft.confirmed} onChange={v=>setDraft(d=>({...d,confirmed:v}))}>
          Confirmo la selección y los permisos de esta configuración.
        </Check>
      </fieldset>
      {state.error&&<p className="notice" role="status">{errorLabel(state.error)}</p>}
      <div className="dialog-actions"><button type="button" className="quiet" disabled={busy} onClick={close}>Volver</button>
        <button type="submit" disabled={tooManyLocal||!usable||!selected||!draft.confirmed||!selected.protocols.includes(draft.protocol)||
          selected.availability!=="available"||draft.mode==="network"&&!draft.networkConsent}>Confirmar selección</button></div>
    </form>
  </dialog>;
}

function MissionTrace({mission}:{mission:MissionProjection}){
  return <section className="trace" aria-label="Actividad de la misión">
    <div className="section-heading"><h2>Actividad de la misión</h2><span className="tag">{phaseLabel[mission.phase]}</span></div>
    <p className="muted">Principal: {mission.selection.label} · {locationLabel(mission.selection.location)} · {mission.selection.protocol==="native_tools"?"Herramientas nativas":"JSON"}</p>
    {mission.phase==="recovery_only"&&<p className="notice">Historial autenticado de recuperación. No habilita nuevas ejecuciones ni reenvíos.</p>}
    {!mission.tasks.length&&<p className="muted">No se informaron tareas secundarias.</p>}
    {mission.tasks.map((task,i)=><article className="task" key={task.handle}>
      <div className="section-heading"><b>Tarea {i+1}</b><span className={"tag "+(["unknown","cancel_requested","stopped_unresolved"].includes(task.state)?"warning":"")}>{stateLabel[task.state]}</span></div>
      <p className="muted">Perfil elegido: {task.label} · {locationLabel(task.location)}</p>
      <p className="plain">{task.objective??"Tarea no disponible para esta vista."}</p>
      {task.error&&<p className="notice">{errorLabel(task.error)}</p>}
      {task.result!==null?<div className="result"><span className="eyebrow">Resultado {task.state==="partial"?"parcial":""}</span><p className="plain">{task.result}</p></div>:
        (task.state==="completed"||task.state==="partial")&&<p className="muted">El host no proporcionó contenido de resultado autorizado.</p>}
      {task.state==="unknown"&&<p className="muted">No se acredita detención ni finalización.</p>}
      {task.state==="stopped_unresolved"&&<p className="muted">La detención física no acredita resultado ni habilita reintentos.</p>}
    </article>)}
    {mission.openEffects>0&&<p className="muted">Efectos pendientes: {mission.openEffects}</p>}
    {mission.unknownEffects>0&&<p className="notice">Efectos inciertos: {mission.unknownEffects}. No se reenviarán automáticamente.</p>}
  </section>;
}

export function LoxiApp({host}:{host:HostPort|null}){
  // Never carry a browser draft or rendered private answer across a session.
  return <BoundApp key={host?.session??"unavailable"} host={host}/>;
}
function BoundApp({host}:{host:HostPort|null}){
  const client=useMemo(()=>new MissionClient(host),[host]);
  const state=useSyncExternalStore(client.subscribe,client.snapshot,client.snapshot);
  const [configure,setConfigure]=useState(false);
  const [prompt,setPrompt]=useState("");
  const [submitted,setSubmitted]=useState("");
  useEffect(()=>{void client.bootstrap();},[client]);
  const canEdit=canConfigure(state);
  const canSend=canEdit&&state.config!==null&&state.catalogue!==null&&prompt.trim().length>0;
  function send(e:FormEvent){
    e.preventDefault();
    if(!canSend)return;
    setSubmitted(prompt);setPrompt("");void client.start(prompt);
  }
  return <div className="shell">
    <header className="topbar"><div className="brand"><span className="mark" aria-hidden="true">L</span><div><b>Loxi</b><small>AI Network</small></div></div>
      <div className="header-actions"><span className="tag">{state.status==="unavailable"?"Host no conectado":state.status==="uncertain"?"Estado incierto":state.status==="history"?"Solo recuperación":"Sesión de Loxi"}</span>
      <button type="button" className="quiet" disabled={!canEdit&&state.status!=="unavailable"} onClick={()=>setConfigure(true)}>Configurar</button></div>
    </header>
    <main className="workspace">
      <section className="chat" aria-label="Chat con el Principal">
        <div className="chat-head"><span className="eyebrow">Chat</span><h1>Tu Principal, tus preferencias</h1>
          <p>Elegí un modelo principal. Loxi coordina únicamente las tareas que ese modelo decide delegar.</p></div>
        {state.status==="unavailable"&&<div className="notice" role="status"><b>La ejecución aún no está disponible.</b>
          <p>Falta el host autorizado que conecta el Coordinator con los proveedores y el transporte. No se enviarán pedidos ni se crearán tareas.</p></div>}
        {state.status==="uncertain"&&<div className="notice" role="alert"><b>Estado de ejecución no acreditado</b>
          <p>No se volverá a enviar el pedido. Consultá únicamente el historial autorizado; la pérdida de registro no permite iniciar otra misión.</p>
          <button type="button" className="quiet" disabled={!!state.busy} onClick={()=>void client.restore()}>Consultar recuperación</button></div>}
        {state.error&&state.status!=="unavailable"&&<p className="notice" role="status">{errorLabel(state.error)}</p>}
        {state.config&&<div className="selection"><span className="eyebrow">Configuración elegida</span>
          <b>{state.config.selection.label}</b>
          <span>{state.config.selection.mode==="local"?"Local privado":"Red autorizada"} · {state.config.permissions.delegation?"Delegación por el Principal":"Sin delegación"} · {state.config.selection.protocol==="native_tools"?"Herramientas nativas":"JSON explícito"}</span>
          {state.config.allowedProfiles!==null&&state.config.permissions.delegation&&<small>Restricción manual de {state.config.allowedProfiles.length} perfiles.</small>}
        </div>}
        {submitted&&<div className="message user-message"><span className="eyebrow">Vos</span><p className="plain">{submitted}</p></div>}
        {state.mission?.answer!==null&&state.mission?.answer!==undefined&&
          <div className="message"><span className="eyebrow">Principal</span><p className="plain">{state.mission.answer}</p></div>}
        {state.cancelSent&&<p className="notice" role="status">Cancelación solicitada. Esto no confirma que las tareas se hayan detenido.</p>}
        {state.busy&&<p className="muted" role="status">Operación en curso. No se reenviará automáticamente.</p>}
        <form className="composer" onSubmit={send}>
          <label htmlFor="prompt" className="sr-only">Tu pedido</label>
          <textarea id="prompt" value={prompt} onChange={e=>setPrompt(e.target.value)} maxLength={65536} rows={3}
            disabled={!canEdit||!state.config} placeholder={state.config?"¿Qué querés hacer?":"Configurá el Principal para empezar"}/>
          <div className="composer-actions">
            {!state.config&&canEdit&&<button type="button" className="quiet" onClick={()=>setConfigure(true)}>Elegir Principal y permisos</button>}
            {state.status==="live"&&<button type="button" className="quiet" disabled={!!state.busy} onClick={()=>void client.refresh()}>Actualizar estado</button>}
            {canCancel(state)&&<button type="button" className="quiet" onClick={()=>void client.cancel()}>Solicitar cancelación</button>}
            <button type="submit" disabled={!canSend}>Enviar</button>
          </div>
        </form>
        <small className="muted">Cada pedido inicia una misión con la configuración confirmada. No se reenvía el historial anterior de forma implícita.</small>
      </section>
      <aside className="activity">{state.mission?<MissionTrace mission={state.mission}/>:<section className="trace">
        <div className="section-heading"><h2>Actividad de la misión</h2></div>
        <p className="muted">Acá verás los perfiles elegidos por el Principal, sus tareas, estados y resultados autorizados.</p>
        <div className="empty-trace">Sin actividad informada</div></section>}</aside>
    </main>
    {configure&&<ConfigurationDialog client={client} state={state} close={()=>setConfigure(false)}/>}
  </div>;
}
