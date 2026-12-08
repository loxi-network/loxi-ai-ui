#![cfg(unix)]
// D1: real NativeMission/Engine/filesystem. All authorities, observations and effects below are synthetic test fixtures; never a production anchor or transport.
use loxi_ai_native_host::{
    Anchor, Anchored, Authority, Commitment, EdgeAuthorization, Fence, Head, MissionKey, OpenMode,
};
use loxi_ai_ui_adapter::coordinator::{ai, core as c};
use loxi_ai_ui_adapter::native::*;
use loxi_ai_ui_adapter::{coordinator::*, *};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::BTreeSet,
    fs,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

fn id(n: u8) -> String {
    hex(&[n; 32])
}
fn payload(n: u8, text: &str) -> c::PayloadRef {
    ai::PayloadFormat::TextPlain
        .reference(
            c::Digest([n; 32]),
            ai::content_digest(text.as_bytes()),
            text.len() as u64,
        )
        .unwrap()
}
fn profile() -> ai::ProfileDescriptor {
    let label = |field, value| Some(ai::LabelField::commitment(field, value).unwrap());
    ai::ProfileDescriptor {
        declaration: ai::ModelDeclaration {
            selector: label(ai::LabelField::Selector, "private-model"),
            artifact: Some(c::Digest([10; 32])),
            version: label(ai::LabelField::Version, "v1"),
            quantization: label(ai::LabelField::Quantization, "q4"),
            runtime: label(ai::LabelField::Runtime, "llama.cpp"),
            runtime_version: label(ai::LabelField::RuntimeVersion, "v1"),
            context_tokens: Some(4096),
            input_modalities: Some(ai::List(vec![ai::Modality::Text])),
            output_modalities: Some(ai::List(vec![ai::Modality::Text])),
            operations: Some(ai::List(vec![ai::Operation::Llm])),
            ..Default::default()
        },
    }
}
fn task() -> TaskArgs {
    TaskArgs {
        task_id: "private-task".into(),
        target: Target::Local {
            alias: "private-local-alias".into(),
            profile: hex(&profile().reference().unwrap().identity.0),
        },
        objective: "Authorized task".into(),
        expected_result: None,
        parameters: OperationArgs::Llm {
            max_output_tokens: 32,
        },
        inputs: vec![],
        outputs: vec![OutputArgs {
            kind: OutputKind::Text,
            media_type: "text/plain".into(),
            max_bytes: 128,
        }],
        required_capabilities: vec![],
        runtime_ms: 8000,
        retry_of: None,
    }
}
fn decision(protocol: Protocol, action: Option<Action>) -> Outcome {
    let reply = match (protocol, action) {
        (Protocol::NativeTools, Some(action)) => {
            let v = serde_json::to_value(action).unwrap();
            PrincipalReply::NativeTools {
                finish: Finish::ToolCalls,
                content: None,
                calls: vec![NativeCall {
                    id: "private-call".into(),
                    name: v["name"].as_str().unwrap().into(),
                    arguments: v["args"].to_string(),
                }],
            }
        }
        (Protocol::Json, Some(action)) => {
            let v = serde_json::to_value(action).unwrap();
            PrincipalReply::Json{finish:Finish::Stop,content:json!({"calls":[{"id":"private-call","name":v["name"],"arguments":v["args"]}],"answer":null}).to_string()}
        }
        (Protocol::NativeTools, None) => PrincipalReply::NativeTools {
            finish: Finish::Stop,
            content: Some("Principal answer".into()),
            calls: vec![],
        },
        (Protocol::Json, None) => PrincipalReply::Json {
            finish: Finish::Stop,
            content: json!({"calls":[],"answer":"Principal answer"}).to_string(),
        },
    };
    Outcome::Decision { reply }
}
fn update(t: &TaskBinding, progress: TaskProgress) -> Outcome {
    Outcome::Task {
        update: TaskUpdate {
            task_id: t.args.task_id.clone(),
            request: t.request.clone(),
            progress,
        },
    }
}
fn completed(t: &TaskBinding) -> Outcome {
    update(
        t,
        TaskProgress::LocalStopped {
            invocation: id(30),
            evidence: id(31),
            report: AiFrame(ai::ResultReport {
                key: t.request.0.key.clone(),
                request_digest: t.request.0.semantic_digest().unwrap(),
                profile: t.request.0.requirement.profile.clone(),
                operation: ai::Operation::Llm,
                status: ai::ResultStatus::Completed,
                outputs: ai::List(vec![ai::ResultOutput {
                    kind: ai::OutputKind::Text,
                    payload: payload(32, "verified output"),
                }]),
                error: None,
            }),
        },
    )
}

const SESSION: &str = "ui_session_000000000";
const CAT: &str = "ui_catalogue_0000000";
const PRINCIPAL: &str = "ui_principal_0000000";
const PROFILE: &str = "ui_profile_000000000";
const MISSION: &str = "ui_mission_000000000";
const TASK: &str = "ui_task_000000000000";
const PROMPT: &str = "private explicit prompt";
const ATTEMPT: &str = "request_000000000003";
const NOW: Clock = Clock {
    utc_ms: 10000,
    monotonic_ms: 1000,
};
static NEXT: AtomicU64 = AtomicU64::new(0);
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let base = fs::canonicalize(std::env::temp_dir()).unwrap();
        loop {
            let p = base.join(format!(
                "loxi-d1-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::DirBuilder::new().mode(0o700).create(&p) {
                Ok(()) => return Self(p),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("{e}"),
            }
        }
    }
    fn snapshot(&self) -> PathBuf {
        fs::read_dir(&self.0)
            .unwrap()
            .find_map(|p| {
                let path = p.unwrap().path().join("snapshot.v1");
                path.exists().then_some(path)
            })
            .unwrap()
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn session() -> Session {
    Session {
        alias: SESSION.into(),
        owner: c::Owner {
            authority: c::AuthorityId([1; 16]),
            kind: c::OwnerKind::Client,
            subject: c::OwnerId([2; 16]),
        },
        identity: id(3),
    }
}
fn catalogue() -> Catalogue {
    Catalogue {
        handle: CAT.into(),
        mode: Mode::Local,
        expires_at: 50_000,
        principals: vec![PrincipalEntry {
            handle: PRINCIPAL.into(),
            label: "Principal".into(),
            location: Location::Local,
            protocols: vec![Protocol::NativeTools, Protocol::Json],
            availability: Availability::Available,
            registration: "private-registration".into(),
            provider: None,
        }],
        profiles: vec![ProfileEntry {
            handle: PROFILE.into(),
            label: "Selected profile".into(),
            availability: Availability::Available,
            target: task().target,
            descriptor: AiFrame(profile()),
        }],
    }
}
fn config(protocol: Protocol) -> Configuration {
    Configuration {
        catalogue: CAT.into(),
        selection: Selection {
            principal: PRINCIPAL.into(),
            label: "Principal".into(),
            location: Location::Local,
            protocol,
            mode: Mode::Local,
        },
        preferences: "Prefer local".into(),
        permissions: Permissions {
            network: false,
            delegation: true,
            local_delegation: true,
            async_tasks: true,
            mailbox: false,
            result_inputs: false,
        },
        allowed_profiles: Some(vec![PROFILE.into()]),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    DenyRequest,
    OmitRequest,
    AfterRequest,
    DenyStart,
    BadOwner,
    BadSession,
    BadPrompt,
    BadMissionAlias,
    DenyOpen,
    OmitSnapshot,
    AfterSnapshot,
    LostCommit,
    DenyView,
    DenyDisplay,
    AfterDisplay,
    WrongResultRef,
    WrongResultBytes,
    WrongTaskAlias,
    WrongAttempt,
    WrongObjective,
    WrongProfile,
    PrebuiltResult,
    Withhold,
    DenyControl,
    WrongHistory,
    StaleCatalogue,
    MissingProvider,
    WrongProvider,
}
struct World {
    root: PathBuf,
    fault: Fault,
    // Positive test-only session initialization. NOT inferred from FS absence.
    virgin_session: bool,
    reserved: Option<String>,
    binding: Option<MissionBinding>,
    nonces: BTreeSet<String>,
    catalogue: Catalogue,
    row: Option<Anchored>,
    virgin_mission: bool,
    history_fence: bool,
    in_request: bool,
    in_anchor: bool,
    snapshot_calls: usize,
    display_calls: usize,
    executions: usize,
    controls: usize,
    prepares: usize,
    catalogues: usize,
    next: Option<Dispatch>,
    task: Option<TaskBinding>,
}
type Shared = Rc<RefCell<World>>;
#[derive(Clone)]
struct FixtureAnchor(Shared);
impl Anchor for FixtureAnchor {
    fn acquire(&mut self, key: MissionKey, scope: [u8; 32], mode: OpenMode) -> Result<Anchored> {
        let mut w = self.0.borrow_mut();
        let a = match (w.row, mode) {
            (None, OpenMode::Create) if w.virgin_mission => {
                w.virgin_mission = false;
                Anchored {
                    fence: Fence {
                        key,
                        scope,
                        generation: 1,
                    },
                    head: Head::Virgin,
                }
            }
            (Some(mut a), OpenMode::History)
                if w.history_fence
                    && a.fence.key == key
                    && a.fence.scope == scope
                    && matches!(a.head, Head::Committed(_)) =>
            {
                w.history_fence = false;
                a.fence.generation += 1;
                a
            }
            _ => return Err(Error::Conflict),
        };
        w.row = Some(a);
        Ok(a)
    }
    fn current(&mut self, fence: Fence) -> Result<Anchored> {
        let a = self.0.borrow().row.ok_or(Error::Uncertain)?;
        if a.fence != fence {
            return Err(Error::Correlation);
        }
        Ok(a)
    }
    fn compare_exchange(
        &mut self,
        fence: Fence,
        expected: Head,
        next: Commitment,
    ) -> Result<Anchored> {
        let mut w = self.0.borrow_mut();
        let a = w.row.ok_or(Error::Uncertain)?;
        let old = match expected {
            Head::Virgin => 0,
            Head::Committed(c) => c.revision,
        };
        if a.fence != fence
            || a.head != expected
            || next.scope != fence.scope
            || next.revision != old + 1
        {
            return Err(Error::Conflict);
        }
        let next = Anchored {
            fence,
            head: Head::Committed(next),
        };
        w.row = Some(next);
        if w.fault == Fault::LostCommit {
            return Err(Error::Uncertain);
        }
        Ok(next)
    }
    fn with_current<T>(
        &mut self,
        fence: Fence,
        expected: Commitment,
        op: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        {
            let mut w = self.0.borrow_mut();
            if w.in_anchor
                || w.row
                    .is_none_or(|a| a.fence != fence || a.head != Head::Committed(expected))
            {
                return Err(Error::Uncertain);
            }
            w.in_anchor = true;
        }
        let value = op();
        let mut w = self.0.borrow_mut();
        w.in_anchor = false;
        if w.fault == Fault::AfterDisplay && w.display_calls > 0 && w.in_request {
            return Err(Error::Uncertain);
        }
        value
    }
}
struct Policy(Shared);
impl Authority for Policy {
    fn authorize_open(&mut self, scope: &Scope, mode: OpenMode) -> Result<()> {
        let w = self.0.borrow();
        if w.fault == Fault::DenyOpen || w.binding.as_ref().is_none_or(|b| &b.spec.scope != scope) {
            return Err(Error::Unauthorized);
        }
        assert!(w.in_request);
        if mode == OpenMode::Create {
            assert!(w.reserved.is_some());
        }
        Ok(())
    }
    fn authorize(&mut self, spec: &MissionSpec, access: Access) -> Result<Clock> {
        let w = self.0.borrow();
        if w.binding.as_ref().is_none_or(|b| &b.spec != spec) {
            return Err(Error::Unauthorized);
        }
        if access == Access::Cancel && w.fault == Fault::DenyControl {
            return Err(Error::Unauthorized);
        }
        Ok(NOW)
    }
    fn with_snapshot(
        &mut self,
        spec: &MissionSpec,
        _: Option<u64>,
        revision: u64,
        bytes: &[u8],
        persist: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        {
            let mut w = self.0.borrow_mut();
            assert!(w.binding.as_ref().is_some_and(|b| b.spec == *spec));
            let v: Value = serde_json::from_slice(bytes).unwrap();
            assert_eq!(v["revision"], revision);
            w.snapshot_calls += 1;
            if w.fault == Fault::OmitSnapshot {
                return Ok(());
            }
        }
        persist()?;
        if self.0.borrow().fault == Fault::AfterSnapshot {
            return Err(Error::Uncertain);
        }
        Ok(())
    }
    fn with_effect(
        &mut self,
        view: &EffectView<'_>,
        op: impl FnOnce(&mut dyn Executor, EdgeAuthorization) -> Result<()>,
    ) -> Result<()> {
        let control = matches!(view.effect, Effect::Stop { .. });
        {
            let w = self.0.borrow();
            assert!(w.in_anchor);
            assert_eq!(
                w.binding.as_ref().unwrap().spec.scope.mission,
                view.key.scope.mission
            );
            let path = fs::read_dir(&w.root)
                .unwrap()
                .find_map(|p| {
                    let p = p.unwrap().path().join("snapshot.v1");
                    p.exists().then_some(p)
                })
                .unwrap();
            let disk: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            assert_eq!(
                disk["effects"][view.key.sequence as usize - 1]["state"],
                "issued"
            );
            if control && w.fault == Fault::DenyControl {
                return Err(Error::Unauthorized);
            }
        }
        op(
            self,
            if control {
                EdgeAuthorization::Control {
                    now: NOW,
                    expires: Clock {
                        utc_ms: NOW.utc_ms + 100,
                        monotonic_ms: NOW.monotonic_ms + 100,
                    },
                }
            } else {
                EdgeAuthorization::Execution(NOW)
            },
        )
    }
    fn verify_result(&mut self, view: &EffectView<'_>, _: &Outcome) -> Result<Clock> {
        let w = self.0.borrow();
        assert!(w.in_anchor);
        assert!(w
            .binding
            .as_ref()
            .is_some_and(|b| b.spec.scope == view.key.scope));
        Ok(NOW)
    }
    fn authorize_view(&mut self, spec: &MissionSpec, view: &MissionView) -> Result<()> {
        let w = self.0.borrow();
        assert!(w.in_anchor);
        assert!(w.binding.as_ref().is_some_and(|b| b.spec == *spec));
        assert!(matches!(w.row.unwrap().head,Head::Committed(c) if c.revision==view.revision));
        if w.fault == Fault::DenyView {
            return Err(Error::Unauthorized);
        }
        Ok(())
    }
}
impl Executor for Policy {
    fn execute(&mut self, e: Execution<'_>) -> Result<Dispatch> {
        let mut w = self.0.borrow_mut();
        assert!(w.in_anchor);
        w.executions += 1;
        if matches!(e.effect, Effect::Stop { .. }) {
            w.controls += 1;
        }
        if let Some(t) = e.task {
            w.task = Some(t.clone());
        }
        w.next.take().ok_or(Error::Unsupported)
    }
}
impl NativePolicy for Policy {
    fn authorize_presentation(
        &mut self,
        b: &MissionBinding,
        view: &MissionView,
        originals: &[OriginalTask],
    ) -> Result<NativePresentation> {
        let mut w = self.0.borrow_mut();
        assert!(w.in_anchor && w.in_request);
        assert!(w.binding.as_ref().is_some_and(|original| original == b));
        w.display_calls += 1;
        if w.fault == Fault::DenyDisplay {
            return Err(Error::Unauthorized);
        }
        let mut metadata = Presentation {
            scope: b.spec.scope.clone(),
            registration: b.spec.principal.registration.clone(),
            handle: b.handle.clone(),
            attempt: b.attempt.clone(),
            selection: b.config.selection.clone(),
            may_start: true,
            tasks: vec![],
        };
        let mut materialized = vec![];
        for (t, original) in view.tasks.iter().zip(originals) {
            assert_eq!(original.binding.args.task_id, t.task_id);
            assert_eq!(original.state, t.state);
            let mut m = TaskPresentation {
                task: t.clone(),
                handle: TASK.into(),
                profile: PROFILE.into(),
                label: "Selected profile".into(),
                objective: Some(original.binding.args.objective.clone()),
                result: None,
                error: None,
            };
            if let Some(TaskProgress::LocalStopped { report, .. }) = &original.terminal {
                if !t.outputs.is_empty() && w.fault != Fault::Withhold {
                    let output = &report.0.outputs.0[0];
                    assert!(output.payload == payload(32, "verified output"));
                    let mut reference = output.payload.clone();
                    let mut bytes = b"verified output".to_vec();
                    if w.fault == Fault::WrongResultRef {
                        reference = payload(32, "forged__ output");
                        bytes = b"forged__ output".to_vec();
                    }
                    if w.fault == Fault::WrongResultBytes {
                        bytes = b"forged__ output".to_vec();
                    }
                    if w.fault == Fault::PrebuiltResult {
                        m.result = Some(AuthorizedText {
                            output: t.outputs[0].clone(),
                            content: "verified output".into(),
                        });
                    }
                    materialized.push(Materialized {
                        task_id: t.task_id.clone(),
                        reference,
                        bytes,
                    });
                }
            }
            if w.fault == Fault::WrongTaskAlias {
                m.handle = "ui_task_changed00000".into();
            }
            if w.fault == Fault::WrongProfile {
                m.profile = PRINCIPAL.into();
            }
            if w.fault == Fault::WrongObjective {
                m.objective = Some("changed objective".into());
            }
            metadata.tasks.push(m);
        }
        if w.fault == Fault::WrongAttempt {
            metadata.attempt = "request_000000099999".into();
        }
        Ok(NativePresentation {
            metadata,
            materialized,
        })
    }
}
struct Gate(Shared);
// Actual B1 codec and NativeMission; response and source authentication
// are synthetic, with no HTTP, inference, credentials or process launch.
use loxi_ai_native_host::principal as p;
struct FixtureProvider {
    registration: p::Registration,
    root: PathBuf,
    scope: Scope,
}
impl p::ProviderGate for FixtureProvider {
    fn authorize(&mut self, call: &p::CallContext<'_>, view: &PrincipalView<'_>) -> Result<()> {
        assert!(call.registration == &self.registration && call.key.scope == self.scope);
        assert!(view.allow_network && view.selection == &self.registration.selection);
        Ok(())
    }
    fn read_context(
        &mut self,
        _: &p::CallContext<'_>,
        reference: &c::PayloadRef,
        max: usize,
    ) -> Result<Vec<u8>> {
        assert!(*reference == payload(5, PROMPT) && max >= PROMPT.len());
        Ok(PROMPT.as_bytes().to_vec())
    }
    fn read_output(
        &mut self,
        _: &p::CallContext<'_>,
        _: &str,
        _: &OutputView,
        _: usize,
    ) -> Result<Option<p::MaterializedOutput>> {
        Err(Error::Unsupported)
    }
    fn exchange(&mut self, req: &p::Request) -> Result<p::Completion> {
        assert!(
            req.correlation.registration == self.registration
                && req.correlation.key.scope == self.scope
        );
        let path = fs::read_dir(&self.root)
            .unwrap()
            .find_map(|p| {
                let p = p.unwrap().path().join("snapshot.v1");
                p.exists().then_some(p)
            })
            .unwrap();
        let snapshot: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(
            snapshot["effects"][req.correlation.key.sequence as usize - 1]["state"],
            "issued"
        );
        let raw = String::from_utf8(req.body.clone()).unwrap();
        for secret in [
            "private-registration",
            "private-mission",
            &id(3),
            &id(5),
            &hex(&[77; 32]),
        ] {
            assert!(!raw.contains(secret));
        }
        assert!(raw.contains(PROMPT));
        let body: Value = serde_json::from_slice(&req.body).unwrap();
        assert_eq!(body["model"], "fixture-model");
        assert_eq!(body["stream"], false);
        let content = match self.registration.selection.protocol {
            Protocol::NativeTools => "remote fixture answer".into(),
            Protocol::Json => json!({"calls":[],"answer":"remote fixture answer"}).to_string(),
        };
        Ok(p::Completion {
            correlation: req.correlation.clone(),
            outcome: p::TransportOutcome::Http {
                status: 200,
                body: serde_json::to_vec(&json!({"object":"chat.completion","model":"fixture-model","choices":[{"index":0,"finish_reason":"stop","message":{"role":"assistant","content":content}}]})).unwrap(),
            }
        })
    }
    fn verify_completion(
        &mut self,
        req: &p::Request,
        completion: &p::Completion,
        normalized: &Outcome,
    ) -> Result<()> {
        assert!(req.correlation == completion.correlation);
        assert!(matches!(normalized, Outcome::Decision { .. }));
        Ok(())
    }
}
impl Gate {
    fn open(&self) -> Open<FixtureAnchor, Policy> {
        Open {
            anchor: FixtureAnchor(self.0.clone()),
            policy: Policy(self.0.clone()),
            provider: None,
        }
    }
}
impl SessionGate<FixtureAnchor, Policy> for Gate {
    fn with_request(
        &mut self,
        s: &Session,
        r: &Request,
        op: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<()> {
        {
            let mut w = self.0.borrow_mut();
            if *s != session()
                || r.session != s.alias
                || w.fault == Fault::DenyRequest
                || !w.nonces.insert(r.request.clone())
            {
                return Err(Error::Unauthorized);
            }
            if w.fault == Fault::OmitRequest {
                return Ok(());
            }
            assert!(!w.in_request);
            w.in_request = true;
        }
        let result = op(self);
        let mut w = self.0.borrow_mut();
        w.in_request = false;
        if w.fault == Fault::AfterRequest {
            return Err(Error::Uncertain);
        }
        result
    }
    fn bootstrap(&mut self, _: &Session) -> Result<Bootstrap<FixtureAnchor, Policy>> {
        let w = self.0.borrow();
        assert!(w.in_request);
        if let Some(binding) = &w.binding {
            return Ok(Bootstrap::History {
                binding: binding.clone(),
                open: self.open(),
            });
        }
        if w.virgin_session && w.reserved.is_none() {
            Ok(Bootstrap::Idle)
        } else {
            Err(Error::Uncertain)
        }
    }
    fn catalogue(&mut self, _: &Session, mode: Mode) -> Result<Catalogue> {
        let mut w = self.0.borrow_mut();
        assert!(w.in_request);
        w.catalogues += 1;
        if mode != w.catalogue.mode {
            return Err(Error::Unauthorized);
        }
        let mut cat = w.catalogue.clone();
        if w.fault == Fault::StaleCatalogue {
            cat.expires_at = NOW.utc_ms;
        }
        Ok(cat)
    }
    fn now(&mut self) -> Result<u64> {
        Ok(NOW.utc_ms)
    }
    fn prepare_start(
        &mut self,
        s: &Session,
        attempt: &str,
        cfg: &Configuration,
        cat: &Catalogue,
        prompt: &str,
        previous: Option<&MissionBinding>,
    ) -> Result<StartMaterial> {
        let mut w = self.0.borrow_mut();
        assert!(w.in_request);
        assert!(cat == &w.catalogue);
        assert_eq!(cfg.permissions.network, cat.mode == Mode::Network);
        w.prepares += 1;
        if !w.virgin_session
            || w.reserved.is_some()
            || previous.is_some()
            || w.fault == Fault::DenyStart
        {
            return Err(Error::Unauthorized);
        }
        w.reserved = Some(attempt.into());
        w.virgin_session = false;
        let mut scope = Scope {
            mission: "private-mission".into(),
            owner: CoreFrame(s.owner.clone()),
            session: s.identity.clone(),
        };
        if w.fault == Fault::BadOwner {
            scope.owner.0.subject = c::OwnerId([9; 16]);
        }
        if w.fault == Fault::BadSession {
            scope.session = id(9);
        }
        let reference = payload(
            5,
            if w.fault == Fault::BadPrompt {
                "wrong prompt"
            } else {
                prompt
            },
        );
        Ok(StartMaterial {
            scope,
            handle: if w.fault == Fault::BadMissionAlias {
                PROFILE.into()
            } else {
                MISSION.into()
            },
            prompt: reference,
            network_filter: AiFrame(ai::ProfileFilter::default()),
            allowed_selectors: None,
            resources: CoreFrame(c::ResourceBounds {
                minimum: c::List(vec![c::ResourceAmount {
                    kind: c::ResourceKind::Cpu,
                    unit: c::Unit::Millicores,
                    amount: 1000,
                }]),
            }),
            deadline_ms: 70_000,
        })
    }
    fn bind_start(&mut self, b: &MissionBinding) -> Result<Open<FixtureAnchor, Policy>> {
        let mut w = self.0.borrow_mut();
        assert!(w.in_request);
        assert_eq!(w.reserved.as_deref(), Some(b.attempt.as_str()));
        assert!(w.binding.is_none());
        assert!(b.spec.principal_context == vec![CoreFrame(payload(5, PROMPT))]);
        assert!(b.spec.allowed_inputs.is_empty());
        w.binding = Some(b.clone());
        w.virgin_mission = true;
        let mut open = self.open();
        if b.spec.principal.location == Location::Remote && w.fault != Fault::MissingProvider {
            use loxi_ai_native_host::principal as p;
            let registration = p::Registration {
                selection: b.spec.principal.clone(),
                model: if w.fault == Fault::WrongProvider {
                    "wrong-model"
                } else {
                    "fixture-model"
                }
                .into(),
                endpoint_binding: [77; 32],
            };
            open.provider = Some((
                registration.clone(),
                Box::new(FixtureProvider {
                    registration,
                    root: w.root.clone(),
                    scope: b.spec.scope.clone(),
                }),
            ));
        }
        Ok(open)
    }
    fn restore(
        &mut self,
        _: &Session,
        mission: Option<&str>,
        attempt: Option<&str>,
    ) -> Result<(MissionBinding, Open<FixtureAnchor, Policy>)> {
        let w = self.0.borrow();
        assert!(w.in_request);
        let mut b = w.binding.clone().ok_or(Error::Uncertain)?;
        if mission.is_some_and(|m| m != b.handle) || attempt.is_some_and(|a| a != b.attempt) {
            return Err(Error::Correlation);
        }
        if w.fault == Fault::WrongHistory {
            b.config.selection.label = "Different label".into();
            b.catalogue.principals[0].label = "Different label".into();
        }
        Ok((b, self.open()))
    }
    fn authorize_mission(&mut self, b: &MissionBinding, cmd: &Command) -> Result<()> {
        let w = self.0.borrow();
        assert!(w.in_request);
        if w.binding.as_ref().is_none_or(|original| original != b) {
            return Err(Error::Correlation);
        }
        if matches!(cmd, Command::Cancel { .. }) && w.fault == Fault::DenyControl {
            return Err(Error::Unauthorized);
        }
        Ok(())
    }
}
type Ui = NativeUi<FixtureAnchor, Policy, Gate>;
fn setup() -> (Temp, Shared, Ui) {
    let temp = Temp::new();
    let w = Rc::new(RefCell::new(World {
        root: temp.0.clone(),
        fault: Fault::None,
        virgin_session: true,
        reserved: None,
        binding: None,
        nonces: BTreeSet::new(),
        catalogue: catalogue(),
        row: None,
        virgin_mission: false,
        history_fence: false,
        in_request: false,
        in_anchor: false,
        snapshot_calls: 0,
        display_calls: 0,
        executions: 0,
        controls: 0,
        prepares: 0,
        catalogues: 0,
        next: None,
        task: None,
    }));
    let ui = NativeUi::new(temp.0.clone(), session(), Gate(w.clone())).unwrap();
    (temp, w, ui)
}
fn request(n: u32, cmd: Command) -> Request {
    Request {
        version: 1,
        session: SESSION.into(),
        request: format!("request_{n:012}"),
        command: cmd,
    }
}
fn send(ui: &mut Ui, n: u32, cmd: Command) -> Value {
    let req = request(n, cmd);
    let nonce = req.request.clone();
    let v = serde_json::to_value(ui.exchange(req)).unwrap();
    assert_eq!(v["version"], 1);
    assert_eq!(v["session"], SESSION);
    assert_eq!(v["request"], nonce);
    v
}
fn cat_command() -> Command {
    Command::Catalogue {
        mode: Mode::Local,
        network_consent: false,
    }
}
fn start_command(protocol: Protocol) -> Command {
    Command::Start {
        config: config(protocol),
        prompt: PROMPT.into(),
    }
}
fn inspect() -> Command {
    Command::Inspect {
        mission: MISSION.into(),
        attempt: ATTEMPT.into(),
    }
}
fn cancel() -> Command {
    Command::Cancel {
        mission: MISSION.into(),
        attempt: ATTEMPT.into(),
    }
}
fn restore() -> Command {
    Command::Restore {
        mission: Some(MISSION.into()),
        attempt: Some(ATTEMPT.into()),
    }
}
fn prepare(ui: &mut Ui) {
    assert_eq!(send(ui, 1, Command::Bootstrap)["kind"], "idle");
    let cat = send(ui, 2, cat_command());
    assert_eq!(cat["kind"], "catalogue");
    assert_eq!(cat["catalogue"]["profiles"][0]["price"], Value::Null);
    assert!(!cat.to_string().contains("private-registration"));
}
fn start(ui: &mut Ui, protocol: Protocol) {
    prepare(ui);
    let v = send(ui, 3, start_command(protocol));
    assert_eq!(v["kind"], "mission", "{v}");
    assert_eq!(v["mission"]["revision"], 1);
    assert_eq!(v["mission"]["startAllowed"], false);
}
fn turn(ui: &mut Ui, w: &Shared, outcome: Outcome) {
    let k = ui.advance().unwrap();
    w.borrow_mut().next = Some(Dispatch::Immediate(outcome));
    assert_eq!(ui.dispatch(&k), Ok(EffectState::Resolved));
}
fn running(ui: &mut Ui, w: &Shared, protocol: Protocol, asynchronous: bool) -> EffectKey {
    let action = if asynchronous {
        Action::StartTask(task())
    } else {
        Action::SpawnAgent(task())
    };
    turn(ui, w, decision(protocol, Some(action)));
    let key = ui.ready().unwrap().pop().unwrap();
    w.borrow_mut().next = Some(Dispatch::Pending);
    assert_eq!(ui.dispatch(&key), Ok(EffectState::Waiting));
    let t = w.borrow().task.clone().unwrap();
    ui.receive(
        &key,
        &update(
            &t,
            TaskProgress::Running {
                binding: Binding::Local { invocation: id(30) },
            },
        ),
    )
    .unwrap();
    key
}
fn finish_task(ui: &mut Ui, w: &Shared, key: &EffectKey) {
    let t = w.borrow().task.clone().unwrap();
    assert_eq!(ui.receive(key, &completed(&t)), Ok(EffectState::Resolved));
}
fn error(v: Value) {
    assert_eq!(v["kind"], "error", "{v}");
    assert!(v.get("mission").is_none());
}
#[test]
fn d1_real_native_local_complete_and_history_both_protocols() {
    for protocol in [Protocol::NativeTools, Protocol::Json] {
        let (temp, w, mut ui) = setup();
        start(&mut ui, protocol);
        let binding = w.borrow().binding.clone().unwrap();
        assert_eq!(binding.attempt, ATTEMPT);
        assert_eq!(
            binding.spec.allowed_profiles,
            Some(vec![task().target.profile().to_owned()])
        );
        assert_eq!(binding.spec.local_choices.len(), 1);
        assert_eq!(binding.spec.principal.protocol, protocol);
        let k = running(&mut ui, &w, protocol, false);
        let v = send(&mut ui, 4, inspect());
        assert_eq!(v["mission"]["tasks"][0]["state"], "running");
        assert_eq!(v["mission"]["tasks"][0]["result"], Value::Null);
        assert_eq!(v["mission"]["startAllowed"], false);
        finish_task(&mut ui, &w, &k);
        let v = send(&mut ui, 5, inspect());
        assert_eq!(v["mission"]["tasks"][0]["result"], "verified output");
        turn(&mut ui, &w, decision(protocol, None));
        let v = send(&mut ui, 6, inspect());
        assert_eq!(v["mission"]["phase"], "answered");
        assert_eq!(v["mission"]["answer"], "Principal answer");
        assert_eq!(v["mission"]["startAllowed"], true);
        let disk: Value = serde_json::from_slice(&fs::read(temp.snapshot()).unwrap()).unwrap();
        assert_eq!(disk["revision"], v["mission"]["revision"]);
        for private in [
            "private-registration",
            "private-mission",
            "private-task",
            "private-local-alias",
            "private-call",
            PROMPT,
            &id(3),
            &id(32),
            &hex(&ai::content_digest(b"verified output").0),
        ] {
            assert!(!v.to_string().contains(private), "{private}");
        }
        assert_eq!(w.borrow().executions, 3);
        drop(ui);
        w.borrow_mut().history_fence = true;
        let mut restored = NativeUi::new(temp.0.clone(), session(), Gate(w.clone())).unwrap();
        let v = send(&mut restored, 7, Command::Bootstrap);
        assert_eq!(v["mission"]["phase"], "recovery_only");
        assert_eq!(v["mission"]["tasks"][0]["result"], "verified output");
        assert_eq!(v["mission"]["startAllowed"], false);
        assert_eq!(restored.advance().err(), Some(Error::RecoveryOnly));
        error(send(&mut restored, 8, cancel()));
        error(send(&mut restored, 9, start_command(protocol)));
        assert_eq!(w.borrow().executions, 3);
    }
}
#[test]
fn d1_result_reference_privacy_and_alias_rejections() {
    for f in [
        Fault::WrongResultRef,
        Fault::WrongResultBytes,
        Fault::PrebuiltResult,
        Fault::WrongTaskAlias,
        Fault::WrongProfile,
        Fault::WrongObjective,
        Fault::WrongAttempt,
        Fault::DenyView,
        Fault::DenyDisplay,
        Fault::AfterDisplay,
    ] {
        let (_temp, w, mut ui) = setup();
        start(&mut ui, Protocol::NativeTools);
        let key = running(&mut ui, &w, Protocol::NativeTools, false);
        assert_eq!(send(&mut ui, 4, inspect())["kind"], "mission");
        finish_task(&mut ui, &w, &key);
        w.borrow_mut().fault = f;
        error(send(&mut ui, 5, inspect()));
        w.borrow_mut().fault = Fault::None;
        error(send(&mut ui, 6, inspect()));
        assert_eq!(ui.advance().err(), Some(Error::RecoveryOnly));
    }
    let (_temp, w, mut ui) = setup();
    start(&mut ui, Protocol::NativeTools);
    let key = running(&mut ui, &w, Protocol::NativeTools, false);
    finish_task(&mut ui, &w, &key);
    w.borrow_mut().fault = Fault::Withhold;
    let v = send(&mut ui, 4, inspect());
    assert_eq!(v["kind"], "mission");
    assert_eq!(v["mission"]["tasks"][0]["result"], Value::Null);
}
#[test]
fn d1_positive_bootstrap_session_and_nonce() {
    let (_temp, w, mut ui) = setup();
    let mut foreign = request(1, Command::Bootstrap);
    foreign.session = "ui_foreign_000000000".into();
    let v = serde_json::to_value(ui.exchange(foreign)).unwrap();
    assert_eq!(v["kind"], "error");
    assert_eq!(v["session"], "");
    assert!(w.borrow().nonces.is_empty());
    w.borrow_mut().virgin_session = false;
    error(send(&mut ui, 1, Command::Bootstrap));
    assert!(w.borrow().row.is_none());
    error(send(&mut ui, 2, cat_command()));
    error(send(&mut ui, 3, start_command(Protocol::NativeTools)));
    let (_temp, w, mut ui) = setup();
    prepare(&mut ui);
    error(send(&mut ui, 2, cat_command()));
    assert_eq!(w.borrow().catalogues, 1);
    let v = send(&mut ui, 3, start_command(Protocol::NativeTools));
    assert_eq!(v["kind"], "mission");
    error(send(&mut ui, 3, start_command(Protocol::NativeTools)));
    assert_eq!(w.borrow().prepares, 1);
}
#[test]
fn d1_consent_catalogue_and_start_mapping_fail_closed() {
    for f in [
        Fault::DenyStart,
        Fault::BadOwner,
        Fault::BadSession,
        Fault::BadPrompt,
        Fault::BadMissionAlias,
        Fault::DenyOpen,
    ] {
        let (_temp, w, mut ui) = setup();
        prepare(&mut ui);
        w.borrow_mut().fault = f;
        error(send(&mut ui, 3, start_command(Protocol::NativeTools)));
        assert!(w.borrow().row.is_none());
        error(send(&mut ui, 4, start_command(Protocol::NativeTools)));
        assert_eq!(w.borrow().prepares, 1);
    }
    for case in 0..6 {
        let (_temp, w, mut ui) = setup();
        prepare(&mut ui);
        let mut c = config(Protocol::NativeTools);
        match case {
            0 => c.selection.label = "Changed label".into(),
            1 => c.permissions.network = true,
            2 => c.permissions.local_delegation = false,
            3 => c.allowed_profiles = Some(vec![PROFILE.into(), PROFILE.into()]),
            4 => c.catalogue = "ui_foreign_000000000".into(),
            _ => c.permissions.mailbox = true,
        }
        if case == 5 {
            c.permissions.async_tasks = false;
        }
        error(send(
            &mut ui,
            3,
            Command::Start {
                config: c,
                prompt: PROMPT.into(),
            },
        ));
        assert_eq!(w.borrow().prepares, 0);
    }
    let (_temp, w, mut ui) = setup();
    assert_eq!(send(&mut ui, 1, Command::Bootstrap)["kind"], "idle");
    error(send(
        &mut ui,
        2,
        Command::Catalogue {
            mode: Mode::Network,
            network_consent: false,
        },
    ));
    assert_eq!(w.borrow().catalogues, 0);
    w.borrow_mut().fault = Fault::StaleCatalogue;
    error(send(&mut ui, 3, cat_command()));
    assert_eq!(w.borrow().catalogues, 1);
}
#[test]
fn d1_catalogue_conflicting_aliases_and_frozen_catalogue() {
    for case in 0..4 {
        let (_temp, w, mut ui) = setup();
        prepare(&mut ui);
        {
            let mut w = w.borrow_mut();
            match case {
                0 => w.catalogue.profiles[0].handle = PRINCIPAL.into(),
                1 => w.catalogue.principals[0].registration = "different-registration".into(),
                2 => w.catalogue.expires_at += 1,
                _ => {
                    w.catalogue.handle = "ui_catalogue_0000001".into();
                    w.catalogue.profiles[0].handle = "ui_profile_000000001".into();
                }
            }
        }
        error(send(&mut ui, 3, cat_command()));
        error(send(&mut ui, 4, start_command(Protocol::NativeTools)));
        assert_eq!(w.borrow().prepares, 0);
    }
}
#[test]
fn d1_cancel_separate_control_unknown_and_no_replay() {
    let (temp, w, mut ui) = setup();
    start(&mut ui, Protocol::NativeTools);
    let key = running(&mut ui, &w, Protocol::NativeTools, true);
    let v = send(&mut ui, 4, cancel());
    assert_eq!(v["mission"]["phase"], "cancelled");
    assert_eq!(v["mission"]["tasks"][0]["state"], "unknown");
    assert_eq!(v["mission"]["startAllowed"], false);
    let controls = ui.ready().unwrap();
    assert_eq!(controls.len(), 1);
    w.borrow_mut().next = Some(Dispatch::Pending);
    assert_eq!(ui.dispatch(&controls[0]), Ok(EffectState::Waiting));
    assert_eq!(w.borrow().controls, 1);
    error(send(&mut ui, 5, cat_command()));
    assert_eq!(ui.dispatch(&key).err(), Some(Error::Conflict));
    drop(ui);
    w.borrow_mut().history_fence = true;
    let mut restored = NativeUi::new(temp.0.clone(), session(), Gate(w.clone())).unwrap();
    let v = send(&mut restored, 6, Command::Bootstrap);
    assert_eq!(v["mission"]["phase"], "recovery_only");
    assert_eq!(v["mission"]["tasks"][0]["state"], "unknown");
    assert_eq!(v["mission"]["openEffects"], 0);
    assert_eq!(v["mission"]["startAllowed"], false);
    assert_eq!(restored.dispatch(&controls[0]), Err(Error::RecoveryOnly));
    assert_eq!(w.borrow().controls, 1);
    let (_temp, w, mut ui) = setup();
    start(&mut ui, Protocol::NativeTools);
    running(&mut ui, &w, Protocol::NativeTools, true);
    w.borrow_mut().fault = Fault::DenyControl;
    error(send(&mut ui, 4, cancel()));
    assert_eq!(w.borrow().controls, 0);
}
#[test]
fn d1_ambiguous_snapshot_and_request_do_not_disclose_or_recreate() {
    for f in [
        Fault::OmitSnapshot,
        Fault::AfterSnapshot,
        Fault::LostCommit,
        Fault::AfterRequest,
        Fault::OmitRequest,
        Fault::DenyRequest,
    ] {
        let (_temp, w, mut ui) = setup();
        prepare(&mut ui);
        w.borrow_mut().fault = f;
        error(send(&mut ui, 3, start_command(Protocol::NativeTools)));
        w.borrow_mut().fault = Fault::None;
        error(send(&mut ui, 4, inspect()));
        error(send(&mut ui, 5, start_command(Protocol::NativeTools)));
        assert!(ui.advance().is_err());
        assert!(w.borrow().prepares <= 1);
        assert_eq!(w.borrow().executions, 0);
    }
    for f in [Fault::OmitSnapshot, Fault::AfterSnapshot, Fault::LostCommit] {
        let (_temp, w, mut ui) = setup();
        start(&mut ui, Protocol::NativeTools);
        let before = w.borrow().display_calls;
        w.borrow_mut().fault = f;
        assert!(ui.advance().is_err());
        w.borrow_mut().fault = Fault::None;
        error(send(&mut ui, 4, inspect()));
        assert_eq!(w.borrow().display_calls, before);
    }
}
#[test]
fn d1_history_exact_attempt_binding_and_missing_or_corrupt_snapshot() {
    let (temp, w, mut ui) = setup();
    start(&mut ui, Protocol::NativeTools);
    w.borrow_mut().fault = Fault::DenyDisplay;
    error(send(&mut ui, 4, inspect()));
    w.borrow_mut().fault = Fault::WrongHistory;
    w.borrow_mut().history_fence = true;
    error(send(&mut ui, 5, restore()));
    w.borrow_mut().fault = Fault::None;
    error(send(
        &mut ui,
        6,
        Command::Restore {
            mission: Some(MISSION.into()),
            attempt: Some("request_000000000999".into()),
        },
    ));
    let v = send(&mut ui, 7, restore());
    assert_eq!(v["mission"]["phase"], "recovery_only");
    assert_eq!(v["mission"]["startAllowed"], false);
    drop(ui);
    w.borrow_mut().history_fence = true;
    fs::remove_file(temp.snapshot()).unwrap();
    let mut restored = NativeUi::new(temp.0.clone(), session(), Gate(w.clone())).unwrap();
    error(send(&mut restored, 8, Command::Bootstrap));
    assert_eq!(w.borrow().prepares, 1);
    error(send(&mut restored, 9, start_command(Protocol::NativeTools)));
    let (temp, w, mut ui) = setup();
    start(&mut ui, Protocol::NativeTools);
    fs::write(temp.snapshot(), b"corrupt").unwrap();
    let before = w.borrow().display_calls;
    error(send(&mut ui, 4, inspect()));
    assert_eq!(w.borrow().display_calls, before);
}

#[test]
fn d1_rollback_valid_old_revision_never_discloses() {
    let (temp, w, mut ui) = setup();
    start(&mut ui, Protocol::NativeTools);
    let old = fs::read(temp.snapshot()).unwrap();
    turn(&mut ui, &w, decision(Protocol::NativeTools, None));
    assert_eq!(
        send(&mut ui, 4, inspect())["mission"]["answer"],
        "Principal answer"
    );
    fs::write(temp.snapshot(), old).unwrap();
    let before = w.borrow().display_calls;
    error(send(&mut ui, 5, inspect()));
    assert_eq!(w.borrow().display_calls, before);
    assert_eq!(ui.advance().err(), Some(Error::RecoveryOnly));
}

#[test]
fn d1_remote_principal_uses_exact_b1_and_explicit_consent() {
    for (protocol, fault) in [
        (Protocol::NativeTools, Fault::None),
        (Protocol::Json, Fault::None),
        (Protocol::NativeTools, Fault::MissingProvider),
        (Protocol::NativeTools, Fault::WrongProvider),
    ] {
        let (_temp, w, mut ui) = setup();
        {
            let mut w = w.borrow_mut();
            w.catalogue.mode = Mode::Network;
            w.catalogue.principals[0].location = Location::Remote;
            w.catalogue.principals[0].provider = Some(ProviderIdentity {
                model: "fixture-model".into(),
                endpoint_binding: [77; 32],
            });
            w.fault = fault;
        }
        assert_eq!(send(&mut ui, 1, Command::Bootstrap)["kind"], "idle");
        let cat = send(
            &mut ui,
            2,
            Command::Catalogue {
                mode: Mode::Network,
                network_consent: true,
            },
        );
        assert_eq!(cat["kind"], "catalogue");
        assert!(!cat.to_string().contains("fixture-model"));
        let mut config = config(protocol);
        config.selection.mode = Mode::Network;
        config.selection.location = Location::Remote;
        config.permissions.network = true;
        config.permissions.local_delegation = false;
        config.allowed_profiles = Some(vec![]);
        let reply = send(
            &mut ui,
            3,
            Command::Start {
                config,
                prompt: PROMPT.into(),
            },
        );
        if fault != Fault::None {
            error(reply);
            assert!(w.borrow().row.is_none());
            assert!(ui.advance().is_err());
            continue;
        }
        assert_eq!(reply["kind"], "mission");
        assert!(w
            .borrow()
            .binding
            .as_ref()
            .unwrap()
            .spec
            .local_choices
            .is_empty());
        let key = ui.advance().unwrap();
        // No delegate executor outcome exists: the pinned B1 adapter must
        // be the one that actually handles this selected remote Principal.
        assert_eq!(ui.dispatch(&key), Ok(EffectState::Resolved));
        let v = send(&mut ui, 4, inspect());
        assert_eq!(v["mission"]["answer"], "remote fixture answer");
        assert_eq!(v["mission"]["selection"]["location"], "remote");
        assert_eq!(w.borrow().executions, 0);
    }
}

fn r2_many_local(w: &Shared, count: usize, mixed: bool) {
    let mut w = w.borrow_mut();
    let original = w.catalogue.profiles[0].clone();
    for i in 1..count {
        let mut entry = original.clone();
        entry.handle = format!("ui_extra_profile_{i:08}");
        if let Target::Local { alias, .. } = &mut entry.target {
            *alias = format!("local-alias-{i}");
        }
        w.catalogue.profiles.push(entry);
    }
    if mixed {
        w.catalogue.mode = Mode::Network;
        let mut remote = original;
        remote.handle = "ui_remote_profile_000".into();
        remote.target = Target::Network {
            profile: remote.target.profile().to_owned(),
        };
        w.catalogue.profiles.push(remote);
    }
}

#[test]
fn d1_r2_local_choice_limit_preflight_keeps_complete_catalogue() {
    for n in [32, 33, 64] {
        let (temp, w, mut ui) = setup();
        r2_many_local(&w, n, false);
        assert_eq!(send(&mut ui, 1, Command::Bootstrap)["kind"], "idle");
        let cat = send(&mut ui, 2, cat_command());
        assert_eq!(cat["catalogue"]["profiles"].as_array().unwrap().len(), n);
        let mut cfg = config(Protocol::NativeTools);
        cfg.allowed_profiles = None;
        let reply = send(
            &mut ui,
            3,
            Command::Start {
                config: cfg,
                prompt: PROMPT.into(),
            },
        );
        if n == 32 {
            assert_eq!(reply["kind"], "mission");
            let r = w.borrow();
            assert_eq!(r.prepares, 1);
            assert_eq!(r.binding.as_ref().unwrap().spec.local_choices.len(), 32);
            assert!(r.binding.as_ref().unwrap().spec.allowed_profiles.is_none());
        } else {
            assert_eq!(reply["kind"], "error");
            assert_eq!(reply["code"], "limit");
            let r = w.borrow();
            assert_eq!(r.prepares, 0);
            assert!(
                r.virgin_session && r.reserved.is_none() && r.binding.is_none() && r.row.is_none()
            );
            assert_eq!(r.snapshot_calls, 0);
            assert_eq!(r.executions, 0);
            assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
            drop(r);
            error(send(&mut ui, 4, start_command(Protocol::NativeTools)));
            assert_eq!(w.borrow().prepares, 0);
        }
    }
}

#[test]
fn d1_r2_mixed_and_optional_restrictions_do_not_truncate_or_rank() {
    for (n, mixed, restrict, delegation) in [
        (32, true, false, true),
        (33, true, true, true),
        (64, false, true, true),
        (64, false, false, false),
    ] {
        let (_temp, w, mut ui) = setup();
        r2_many_local(&w, n, mixed);
        assert_eq!(send(&mut ui, 1, Command::Bootstrap)["kind"], "idle");
        let cat = send(
            &mut ui,
            2,
            Command::Catalogue {
                mode: if mixed { Mode::Network } else { Mode::Local },
                network_consent: mixed,
            },
        );
        assert_eq!(
            cat["catalogue"]["profiles"].as_array().unwrap().len(),
            n + usize::from(mixed)
        );
        let mut cfg = config(Protocol::NativeTools);
        cfg.selection.mode = if mixed { Mode::Network } else { Mode::Local };
        cfg.permissions.network = mixed;
        cfg.permissions.delegation = delegation;
        cfg.permissions.local_delegation = delegation;
        cfg.permissions.async_tasks = delegation;
        // Exact user restriction selects the LAST 32 local aliases, not the
        // first 32 or a score-based subset, plus remote if present.
        cfg.allowed_profiles = if !delegation {
            Some(vec![])
        } else if restrict {
            let w = w.borrow();
            Some(
                w.catalogue
                    .profiles
                    .iter()
                    .skip(n - 32)
                    .map(|p| p.handle.clone())
                    .collect(),
            )
        } else {
            None
        };
        let expected: Vec<_> = w
            .borrow()
            .catalogue
            .profiles
            .iter()
            .filter_map(|p| match &p.target {
                Target::Local { alias, .. }
                    if delegation
                        && cfg
                            .allowed_profiles
                            .as_ref()
                            .is_none_or(|a| a.contains(&p.handle)) =>
                {
                    Some(alias.clone())
                }
                _ => None,
            })
            .collect();
        let v = send(
            &mut ui,
            3,
            Command::Start {
                config: cfg,
                prompt: PROMPT.into(),
            },
        );
        assert_eq!(v["kind"], "mission", "{v}");
        let w = w.borrow();
        let actual: Vec<_> = w
            .binding
            .as_ref()
            .unwrap()
            .spec
            .local_choices
            .iter()
            .map(|c| c.alias.clone())
            .collect();
        assert_eq!(actual, expected);
        assert_eq!(actual.len(), if delegation { 32 } else { 0 });
    }
}

#[test]
fn d1_r2_same_revision_withholding_and_widening_require_denial() {
    for initially_withheld in [false, true] {
        let (temp, w, mut ui) = setup();
        start(&mut ui, Protocol::NativeTools);
        let k = running(&mut ui, &w, Protocol::NativeTools, false);
        finish_task(&mut ui, &w, &k);
        w.borrow_mut().fault = if initially_withheld {
            Fault::Withhold
        } else {
            Fault::None
        };
        let first = send(&mut ui, 4, inspect());
        assert_eq!(first["kind"], "mission");
        assert_eq!(
            first["mission"]["tasks"][0]["result"],
            if initially_withheld {
                Value::Null
            } else {
                json!("verified output")
            }
        );
        let same = send(&mut ui, 5, inspect());
        assert_eq!(same["mission"], first["mission"]);
        let disk = fs::read(temp.snapshot()).unwrap();
        let count = w.borrow().executions;
        w.borrow_mut().fault = if initially_withheld {
            Fault::None
        } else {
            Fault::Withhold
        };
        let denied = send(&mut ui, 6, inspect());
        assert_eq!(denied["kind"], "error");
        assert_eq!(denied["code"], "unauthorized");
        assert!(denied.get("mission").is_none());
        assert!(!denied.to_string().contains("verified output"));
        assert_eq!(fs::read(temp.snapshot()).unwrap(), disk);
        w.borrow_mut().fault = Fault::None;
        error(send(&mut ui, 7, inspect()));
        error(send(&mut ui, 8, start_command(Protocol::NativeTools)));
        assert_eq!(ui.dispatch(&k), Err(Error::RecoveryOnly));
        assert_eq!(w.borrow().executions, count);
        // Explicit historical recovery may newly authorize a redacted view,
        // only on the actual persisted RecoveryOnly revision.
        w.borrow_mut().history_fence = true;
        w.borrow_mut().fault = Fault::Withhold;
        let history = send(&mut ui, 9, restore());
        assert_eq!(history["mission"]["phase"], "recovery_only");
        assert_eq!(
            history["mission"]["revision"].as_u64().unwrap(),
            first["mission"]["revision"].as_u64().unwrap() + 1
        );
        assert_eq!(history["mission"]["tasks"][0]["result"], Value::Null);
        assert_eq!(history["mission"]["startAllowed"], false);
        let actual: Value = serde_json::from_slice(&fs::read(temp.snapshot()).unwrap()).unwrap();
        assert_eq!(actual["revision"], history["mission"]["revision"]);
        assert_eq!(ui.advance().err(), Some(Error::RecoveryOnly));
        assert_eq!(w.borrow().executions, count);
    }
}

#[test]
fn d1_r2_revocation_after_callback_and_during_reconfiguration() {
    for f in [Fault::AfterRequest, Fault::AfterDisplay, Fault::Withhold] {
        let (temp, w, mut ui) = setup();
        start(&mut ui, Protocol::NativeTools);
        let key = running(&mut ui, &w, Protocol::NativeTools, false);
        finish_task(&mut ui, &w, &key);
        turn(&mut ui, &w, decision(Protocol::NativeTools, None));
        let v = send(&mut ui, 4, inspect());
        assert_eq!(v["mission"]["tasks"][0]["result"], "verified output");
        assert_eq!(v["mission"]["startAllowed"], true);
        let disk = fs::read(temp.snapshot()).unwrap();
        let count = w.borrow().executions;
        w.borrow_mut().fault = f;
        let result = send(&mut ui, 5, cat_command());
        assert_eq!(result["kind"], "error");
        assert!(result.get("mission").is_none());
        assert!(!result.to_string().contains("verified output"));
        assert_eq!(fs::read(temp.snapshot()).unwrap(), disk);
        w.borrow_mut().fault = Fault::None;
        error(send(&mut ui, 6, inspect()));
        assert_eq!(ui.dispatch(&key), Err(Error::RecoveryOnly));
        assert_eq!(w.borrow().executions, count);
        assert_eq!(w.borrow().prepares, 1);
    }
}

#[test]
fn d1_r2_real_progress_does_not_mask_withdrawn_disclosure() {
    let (temp, w, mut ui) = setup();
    start(&mut ui, Protocol::NativeTools);
    let key = running(&mut ui, &w, Protocol::NativeTools, false);
    finish_task(&mut ui, &w, &key);
    let prior = send(&mut ui, 4, inspect());
    assert_eq!(prior["mission"]["tasks"][0]["result"], "verified output");
    turn(&mut ui, &w, decision(Protocol::NativeTools, None));
    let disk = fs::read(temp.snapshot()).unwrap();
    let actual: Value = serde_json::from_slice(&disk).unwrap();
    assert!(actual["revision"].as_u64().unwrap() > prior["mission"]["revision"].as_u64().unwrap());
    w.borrow_mut().fault = Fault::Withhold;
    let denied = send(&mut ui, 5, inspect());
    assert_eq!(denied["code"], "unauthorized");
    assert_eq!(denied["kind"], "error");
    assert!(denied.get("mission").is_none());
    assert_eq!(fs::read(temp.snapshot()).unwrap(), disk);
    assert_eq!(ui.advance().err(), Some(Error::RecoveryOnly));
}
