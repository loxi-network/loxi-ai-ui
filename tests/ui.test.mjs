// Offline DOM test only. No browser process, transport, provider or production
// fixture. The loader transpiles the real TSX component using the installed TS.
import { registerHooks } from "node:module";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import test from "node:test";
import assert from "node:assert/strict";
import ts from "typescript";
import { JSDOM } from "jsdom";

const hook=registerHooks({
  resolve(specifier,context,next){
    if(context.parentURL?.endsWith("/app/loxi-app.tsx")&&["./mission-client","./host-contract"].includes(specifier))
      return next(specifier+".ts",context);
    return next(specifier,context);
  },
  load(url,context,next){
    if(url.endsWith("/app/loxi-app.tsx")){
      const source=ts.transpileModule(readFileSync(fileURLToPath(url),"utf8"),{
        compilerOptions:{module:ts.ModuleKind.ESNext,target:ts.ScriptTarget.ES2022,jsx:ts.JsxEmit.ReactJSX}
      }).outputText;
      return {format:"module",source,shortCircuit:true};
    }
    return next(url,context);
  }
});
const dom=new JSDOM("<!doctype html><html><body><div id='root'></div></body></html>",{pretendToBeVisual:true});
const globalKeys=["window","document","navigator","HTMLElement","HTMLDialogElement","Event","IS_REACT_ACT_ENVIRONMENT"];
const originals=new Map(globalKeys.map(k=>[k,Object.getOwnPropertyDescriptor(globalThis,k)]));
for(const k of globalKeys){
  Object.defineProperty(globalThis,k,{value:k==="IS_REACT_ACT_ENVIRONMENT"?true:dom.window[k],configurable:true,writable:true});
}
dom.window.HTMLDialogElement.prototype.showModal=function(){this.open=true;};
dom.window.HTMLDialogElement.prototype.close=function(){this.open=false;};
const React=await import("react");
const { createRoot }=await import("react-dom/client");
const { LoxiApp }=await import("../app/loxi-app.tsx");
const { COORDINATOR_REV }=await import("../app/host-contract.ts");
const { act }=React;
const root=createRoot(document.getElementById("root"));
const ui=name=>"ui_"+name.padEnd(24,"_");
const button=(label,scope=document)=>[...scope.querySelectorAll("button")].find(b=>b.textContent.trim()===label);
const change=async(element,value)=>{
  await act(async()=>{element.value=value;element.dispatchEvent(new dom.window.Event("change",{bubbles:true}));});
};
const click=async(element)=>{assert.ok(element);await act(async()=>{element.click();});};
const checkByText=(needle,scope=document)=>[...scope.querySelectorAll("label")].find(l=>l.textContent.includes(needle))?.querySelector("input");
const hostSession=ui("session");
const local=ui("local");
const remote=ui("remote");
const profile=ui("profile");
const render=async host=>{await act(async()=>{root.render(React.createElement(LoxiApp,{host}));});};
const catalog=mode=>({handle:ui("catalog-"+mode),mode,expiresAt:Date.now()+600000,
  principals:[{handle:local,label:"Modelo local",location:"local",protocols:["native_tools"],availability:"available"},
    ...(mode==="network"?[{handle:remote,label:"Modelo remoto",location:"remote",protocols:["json"],availability:"available"}]:[])],
  profiles:[{handle:profile,label:"Perfil exacto",location:"local",availability:"unknown",price:null}]});
test("real UI has no fake execution when host is absent",async()=>{
  await render(null);
  assert.match(document.body.textContent,/Host no conectado/);
  assert.ok(button("Enviar").disabled);
  await click(button("Configurar"));
  assert.equal(document.querySelectorAll("dialog").length,1);
  assert.ok(document.querySelector("dialog fieldset").disabled);
  assert.ok(button("Confirmar selección").disabled);
  await click(button("Volver"));
});
test("real UI single modal, consent, selected task projection, cancellation and reconfiguration",async()=>{
  const requests=[];let m;
  const host={version:1,coordinator:COORDINATOR_REV,session:hostSession,exchange:async r=>{
    requests.push(structuredClone(r));
    let body;
    if(r.kind==="bootstrap")body={kind:"idle"};
    else if(r.kind==="catalogue")body={kind:"catalogue",catalogue:catalog(r.mode)};
    else if(r.kind==="start"){
      m={handle:ui("mission"),attempt:r.request,selection:r.config.selection,revision:1,phase:"active",answer:null,
        tasks:[{handle:ui("task"),profile,label:"Perfil elegido",location:"local",objective:"Tarea autorizada",
          state:"running",result:null,error:null}],openEffects:1,unknownEffects:0,error:null,startAllowed:false};
      body={kind:"mission",mission:m};
    }else if(r.kind==="cancel"){
      m={...m,revision:2,phase:"cancelled",tasks:[{...m.tasks[0],state:"unknown"}],openEffects:1};
      body={kind:"mission",mission:m};
    }else if(r.kind==="inspect"){
      m={...m,revision:3,openEffects:0,unknownEffects:0,startAllowed:true,
        tasks:[{...m.tasks[0],state:"completed",result:"<script>no HTML</script>"}]};
      body={kind:"mission",mission:m};
    }else throw Error("unexpected host request");
    return {version:1,session:r.session,request:r.request,...body};
  }};
  await render(host);
  await click(button("Configurar"));
  let dialog=document.querySelector("dialog");
  assert.equal(dialog.open,true);
  assert.ok(dialog.querySelector("#principal"));
  assert.ok(dialog.querySelector("#preferences"));
  assert.ok(checkByText("Permitir delegación automática",dialog).checked);
  assert.ok(button("Confirmar selección",dialog).disabled);
  await click(button("Consultar opciones",dialog));
  assert.deepEqual(requests.map(r=>r.kind),["bootstrap","catalogue"]);
  assert.equal(requests[1].mode,"local");assert.equal(requests[1].networkConsent,false);
  await change(dialog.querySelector("#principal"),local);
  assert.ok(button("Confirmar selección",dialog).disabled);
  await click(checkByText("Confirmo la selección",dialog));
  assert.equal(button("Confirmar selección",dialog).disabled,false);
  await click(button("Confirmar selección",dialog));
  assert.equal(document.querySelector("dialog"),null);
  assert.match(document.body.textContent,/Modelo local/);
  const prompt=document.querySelector("#prompt");
  await act(async()=>{
    Object.getOwnPropertyDescriptor(dom.window.HTMLTextAreaElement.prototype,"value").set.call(prompt,"Mi pedido");
    prompt.dispatchEvent(new dom.window.Event("input",{bubbles:true}));
  });
  assert.equal(button("Enviar").disabled,false);
  await click(button("Enviar"));
  assert.deepEqual(requests.map(r=>r.kind),["bootstrap","catalogue","start"]);
  assert.equal(requests[2].prompt,"Mi pedido");
  assert.equal(requests[2].config.allowedProfiles,null);
  assert.equal(requests[2].config.permissions.network,false);
  assert.match(document.body.textContent,/Perfil elegido/);
  assert.match(document.body.textContent,/Tarea autorizada/);
  assert.match(document.body.textContent,/En ejecución/);
  assert.ok(!document.body.textContent.includes(ui("task")));
  await click(button("Solicitar cancelación"));
  assert.match(document.body.textContent,/Estado incierto/);
  assert.match(document.body.textContent,/no confirma que las tareas se hayan detenido/);
  assert.equal(button("Solicitar cancelación"),undefined);
  assert.ok(button("Configurar").disabled);
  await click(button("Actualizar estado"));
  assert.match(document.body.textContent,/Completada/);
  assert.match(document.body.textContent,/<script>no HTML<\/script>/);
  assert.equal(document.querySelector("script"),null);
  await click(button("Configurar"));
  dialog=document.querySelector("dialog");
  await click(checkByText("Red Loxi",dialog));
  assert.ok(button("Consultar opciones",dialog).disabled);
  assert.equal(requests.filter(r=>r.kind==="catalogue").length,1);
  await click(checkByText("Acepto que el Principal remoto",dialog));
  await click(button("Consultar opciones",dialog));
  assert.equal(requests.at(-1).mode,"network");assert.equal(requests.at(-1).networkConsent,true);
  await change(dialog.querySelector("#principal"),remote);
  assert.ok(button("Confirmar selección",dialog).disabled,"native unsupported: no implicit switch");
  assert.equal(dialog.querySelector("#protocol").value,"native_tools");
  await change(dialog.querySelector("#protocol"),"json");
  assert.ok(button("Confirmar selección",dialog).disabled,"new confirmation required");
  await click(checkByText("Confirmo la selección",dialog));
  await click(button("Confirmar selección",dialog));
  assert.match(document.body.textContent,/Modelo remoto/);
  assert.equal(requests.filter(r=>r.kind==="start").length,1);
  // Session replacement must not render another owner's prompt or result.
  await render(null);
  assert.ok(!document.body.textContent.includes("Mi pedido"));
  assert.ok(!document.body.textContent.includes("no HTML"));
});
test("D1 R2 33 local profiles remain listed; explicit permission change, never mandatory agent",async()=>{
  const requests=[];
  const host={version:1,coordinator:COORDINATOR_REV,session:hostSession,exchange:async r=>{
    requests.push(structuredClone(r));
    const c=catalog("local");
    c.profiles=Array.from({length:33},(_,i)=>({...c.profiles[0],handle:ui("local-"+i)}));
    const body=r.kind==="bootstrap"?{kind:"idle"}:{kind:"catalogue",catalogue:c};
    assert.ok(["bootstrap","catalogue"].includes(r.kind));
    return {version:1,session:r.session,request:r.request,...body};
  }};
  await render(host);
  await click(button("Configurar"));
  const dialog=document.querySelector("dialog");
  await click(button("Consultar opciones",dialog));
  await change(dialog.querySelector("#principal"),local);
  await click(checkByText("Confirmo la selección",dialog));
  assert.ok(button("Confirmar selección",dialog).disabled);
  assert.match(dialog.textContent,/más de 32 perfiles locales/);
  assert.equal(requests.length,2);
  await click(checkByText("Limitar perfiles secundarios",dialog));
  assert.equal(dialog.querySelectorAll(".profiles input").length,33);
  await click(checkByText("Confirmo la selección",dialog));
  assert.equal(button("Confirmar selección",dialog).disabled,false,"empty explicit restriction allows no secondary agents");
  await click(checkByText("Permitir delegación automática",dialog));
  await click(checkByText("Confirmo la selección",dialog));
  assert.equal(button("Confirmar selección",dialog).disabled,false);
  await click(button("Confirmar selección",dialog));
  assert.equal(document.querySelector("dialog"),null);
  assert.equal(requests.length,2);
  await render(null);
});
test.after(async()=>{
  await act(async()=>root.unmount());
  hook.deregister();dom.window.close();
  for(const [k,v] of originals){if(v)Object.defineProperty(globalThis,k,v);else delete globalThis[k];}
});
