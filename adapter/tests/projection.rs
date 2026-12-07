// Synthetic in-memory test authority only. Real Coordinator, no actual provider,
// runtime, network, storage, or physical stop claim.
use loxi_ai_ui_adapter::coordinator::{ai, core as c};
use loxi_ai_ui_adapter::{coordinator::*, *};
use serde_json::{json, Value};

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
fn spec(protocol: Protocol) -> MissionSpec {
    MissionSpec {
        scope: Scope {
            mission: "private-mission".into(),
            owner: CoreFrame(c::Owner {
                authority: c::AuthorityId([1; 16]),
                kind: c::OwnerKind::Client,
                subject: c::OwnerId([2; 16]),
            }),
            session: id(3),
        },
        principal: PrincipalSelection {
            registration: "private-registration".into(),
            location: Location::Local,
            protocol,
        },
        allow_network: false,
        allow_delegation: true,
        allow_async: true,
        allow_mailbox: false,
        allow_result_inputs: false,
        preferences: "Prefer local".into(),
        allowed_profiles: None,
        allowed_selectors: None,
        network_filter: AiFrame(ai::ProfileFilter::default()),
        local_choices: vec![LocalChoice {
            alias: "private-local-alias".into(),
            descriptor: AiFrame(profile()),
        }],
        resources: CoreFrame(c::ResourceBounds {
            minimum: c::List(vec![c::ResourceAmount {
                kind: c::ResourceKind::Cpu,
                unit: c::Unit::Millicores,
                amount: 1000,
            }]),
        }),
        principal_context: vec![CoreFrame(payload(5, "private history"))],
        allowed_inputs: vec![],
        deadline_ms: 70_000,
    }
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

struct Fixture {
    spec: MissionSpec,
    journal: Option<(u64, Vec<u8>)>,
    clock: Clock,
    next: Option<Dispatch>,
    task: Option<TaskBinding>,
    executions: usize,
    view_allowed: bool,
    display_allowed: bool,
    result_allowed: bool,
    display_mode: u8,
    may_start: bool,
}
impl Fixture {
    fn new(protocol: Protocol) -> Self {
        Self {
            spec: spec(protocol),
            journal: None,
            clock: Clock {
                utc_ms: 10000,
                monotonic_ms: 1000,
            },
            next: None,
            task: None,
            executions: 0,
            view_allowed: true,
            display_allowed: true,
            result_allowed: true,
            display_mode: 0,
            may_start: true,
        }
    }
}
impl Host for Fixture {
    fn authorize(&mut self, s: &MissionSpec, _: Access) -> Result<Clock> {
        if s.scope != self.spec.scope {
            return Err(Error::Unauthorized);
        };
        Ok(self.clock)
    }
    fn persist(&mut self, s: &Scope, expected: Option<u64>, rev: u64, data: &[u8]) -> Result<()> {
        if s != &self.spec.scope || self.journal.as_ref().map(|j| j.0) != expected {
            return Err(Error::Conflict);
        }
        self.journal = Some((rev, data.to_vec()));
        Ok(())
    }
    fn load(&mut self, s: &Scope, max: usize) -> Result<Vec<u8>> {
        if s != &self.spec.scope {
            return Err(Error::Unauthorized);
        }
        let bytes = &self.journal.as_ref().ok_or(Error::Correlation)?.1;
        if bytes.len() > max {
            return Err(Error::Limit);
        };
        Ok(bytes.clone())
    }
    fn with_effect(
        &mut self,
        view: &EffectView<'_>,
        op: impl FnOnce(&mut dyn Executor) -> Result<()>,
    ) -> Result<()> {
        if view.key.scope != self.spec.scope {
            return Err(Error::Unauthorized);
        }
        let stored: Value = serde_json::from_slice(&self.journal.as_ref().unwrap().1).unwrap();
        assert_eq!(
            stored["effects"][(view.key.sequence - 1) as usize]["state"],
            "issued"
        );
        op(self)
    }
    fn verify_result(&mut self, view: &EffectView<'_>, _: &Outcome) -> Result<Clock> {
        if !self.result_allowed || view.key.scope != self.spec.scope {
            return Err(Error::Unauthorized);
        };
        Ok(self.clock)
    }
    fn authorize_view(&mut self, s: &MissionSpec, _: &MissionView) -> Result<()> {
        if !self.view_allowed || s.scope != self.spec.scope {
            return Err(Error::Unauthorized);
        };
        Ok(())
    }
}
impl Executor for Fixture {
    fn execute(&mut self, e: Execution<'_>) -> Result<Dispatch> {
        self.executions += 1;
        if let Some(t) = e.task {
            self.task = Some(t.clone())
        }
        self.next.take().ok_or(Error::Unsupported)
    }
}
impl DisplayAuthority for Fixture {
    fn authorize_projection(&mut self, scope: &Scope, view: &MissionView) -> Result<Presentation> {
        if !self.display_allowed || scope != &self.spec.scope {
            return Err(Error::Unauthorized);
        }
        let mut p = Presentation {
            scope: scope.clone(),
            registration: self.spec.principal.registration.clone(),
            handle: "ui_mission_000000000".into(),
            attempt: "attempt_000000000000".into(),
            selection: Selection {
                principal: "ui_principal_0000000".into(),
                label: "Principal".into(),
                location: self.spec.principal.location,
                protocol: self.spec.principal.protocol,
                mode: Mode::Local,
            },
            tasks: view
                .tasks
                .iter()
                .map(|t| TaskPresentation {
                    task: t.clone(),
                    handle: "ui_task_000000000000".into(),
                    profile: "ui_profile_000000000".into(),
                    label: "Selected profile".into(),
                    objective: Some("Authorized task".into()),
                    result: t.outputs.first().map(|o| AuthorizedText {
                        output: o.clone(),
                        content: "verified output".into(),
                    }),
                    error: None,
                })
                .collect(),
            may_start: self.may_start,
        };
        match self.display_mode {
            1 => p.registration = "foreign".into(),
            2 => p.scope.mission = "foreign".into(),
            3 => {
                p.selection.protocol = if p.selection.protocol == Protocol::Json {
                    Protocol::NativeTools
                } else {
                    Protocol::Json
                }
            }
            4 => p.tasks[0].task.task_id = "foreign".into(),
            5 => p.tasks[0].handle = "private-task-id-000000000".into(),
            6 => p.tasks[0].result.as_mut().unwrap().output.id = id(90),
            7 => p.tasks[0].result.as_mut().unwrap().content = "wrong length".into(),
            8 => p.tasks[0].result = None,
            _ => (),
        };
        Ok(p)
    }
}
fn snapshot(u: &UiCoordinator, h: &mut Fixture) -> Value {
    serde_json::to_value(u.project(h).unwrap()).unwrap()
}
fn turn(u: &mut UiCoordinator, h: &mut Fixture, decision: Outcome) {
    let k = u.advance(h).unwrap();
    h.next = Some(Dispatch::Immediate(decision));
    assert_eq!(u.dispatch(&k, h), Ok(EffectState::Resolved));
}
#[test]
fn actual_coordinator_projects_exact_task_and_answer_for_both_protocols() {
    for protocol in [Protocol::NativeTools, Protocol::Json] {
        let mut h = Fixture::new(protocol);
        let mut u = UiCoordinator::create(h.spec.clone(), &mut h).unwrap();
        assert_eq!(snapshot(&u, &mut h)["startAllowed"], false);
        turn(
            &mut u,
            &mut h,
            decision(protocol, Some(Action::SpawnAgent(task()))),
        );
        let key = u.ready(&mut h).unwrap().pop().unwrap();
        h.next = Some(Dispatch::Pending);
        assert_eq!(u.dispatch(&key, &mut h), Ok(EffectState::Waiting));
        let t = h.task.clone().unwrap();
        u.receive(
            &key,
            &update(
                &t,
                TaskProgress::Running {
                    binding: Binding::Local { invocation: id(30) },
                },
            ),
            &mut h,
        )
        .unwrap();
        let running = snapshot(&u, &mut h);
        assert_eq!(running["tasks"][0]["state"], "running");
        assert_eq!(running["tasks"][0]["result"], Value::Null);
        h.result_allowed = false;
        assert_eq!(
            u.receive(&key, &completed(&t), &mut h),
            Err(Error::Unauthorized)
        );
        h.result_allowed = true;
        assert_eq!(
            u.receive(&key, &completed(&t), &mut h),
            Ok(EffectState::Resolved)
        );
        assert_eq!(
            snapshot(&u, &mut h)["tasks"][0]["result"],
            "verified output"
        );
        turn(&mut u, &mut h, decision(protocol, None));
        let v = snapshot(&u, &mut h);
        assert_eq!(v["phase"], "answered");
        assert_eq!(v["answer"], "Principal answer");
        assert_eq!(v["startAllowed"], true);
        assert_eq!(v["tasks"][0]["state"], "completed");
        let raw = v.to_string();
        for private in [
            "private-registration",
            "private-task",
            "private-call",
            "private-local-alias",
            "private-mission",
            "private history",
            &id(3),
            &id(32),
        ] {
            assert!(!raw.contains(private));
        }
        for mode in 1..=7 {
            h.display_mode = mode;
            assert_eq!(u.project(&mut h).err(), Some(Error::Correlation));
        }
        h.display_mode = 8;
        assert_eq!(snapshot(&u, &mut h)["tasks"][0]["result"], Value::Null);
        h.display_mode = 0;
        h.view_allowed = false;
        assert_eq!(u.project(&mut h).err(), Some(Error::Unauthorized));
        h.view_allowed = true;
        h.display_allowed = false;
        assert_eq!(u.project(&mut h).err(), Some(Error::Unauthorized));
        h.display_allowed = true;
        h.may_start = false;
        assert_eq!(snapshot(&u, &mut h)["startAllowed"], false);
        h.may_start = true;
        let scope = h.spec.scope.clone();
        let mut restored = UiCoordinator::restore(&scope, &mut h).unwrap();
        let recovered = snapshot(&restored, &mut h);
        assert_eq!(recovered["phase"], "recovery_only");
        assert_eq!(recovered["startAllowed"], false);
        assert_eq!(recovered["tasks"][0]["state"], "completed");
        assert_eq!(restored.advance(&mut h).err(), Some(Error::RecoveryOnly));
        assert_eq!(restored.dispatch(&key, &mut h), Err(Error::RecoveryOnly));
        assert_eq!(h.executions, 3);
    }
}
#[test]
fn actual_unknown_and_cancel_are_not_positive_stop_or_new_start() {
    let mut h = Fixture::new(Protocol::NativeTools);
    let mut u = UiCoordinator::create(h.spec.clone(), &mut h).unwrap();
    turn(
        &mut u,
        &mut h,
        decision(Protocol::NativeTools, Some(Action::StartTask(task()))),
    );
    let k = u.ready(&mut h).unwrap().pop().unwrap();
    h.next = Some(Dispatch::Pending);
    u.dispatch(&k, &mut h).unwrap();
    let t = h.task.clone().unwrap();
    u.receive(
        &k,
        &update(
            &t,
            TaskProgress::Running {
                binding: Binding::Local { invocation: id(30) },
            },
        ),
        &mut h,
    )
    .unwrap();
    u.cancel(&mut h).unwrap();
    let v = snapshot(&u, &mut h);
    assert_eq!(v["phase"], "cancelled");
    assert_eq!(v["tasks"][0]["state"], "unknown");
    assert_eq!(v["startAllowed"], false);
    assert_eq!(v["tasks"][0]["result"], Value::Null);
    let scope = h.spec.scope.clone();
    let mut restored = UiCoordinator::restore(&scope, &mut h).unwrap();
    assert_eq!(snapshot(&restored, &mut h)["startAllowed"], false);
    assert_eq!(restored.cancel(&mut h), Err(Error::RecoveryOnly));
}
