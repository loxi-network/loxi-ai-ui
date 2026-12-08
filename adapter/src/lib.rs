use loxi_ai_coordinator::{
    EffectKey, EffectState, Engine, Error, Failure, Host, Location, MissionSpec, MissionView,
    Observation, Outcome, OutputView, Phase, PrincipalSelection, Protocol, Result, Scope,
    TaskState, TaskView,
};
use serde::Serialize;

// Privileged integration library, never a browser API. The host still owns
// execution, grants, persistence, identities, clocks and data authorization.
pub use loxi_ai_coordinator as coordinator;
pub const COORDINATOR_REV: &str = "78474cff0be33169c3d26cc65ca70f137dca454a";
pub const PORT_VERSION: u8 = 1;
#[cfg(unix)]
pub mod native;

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Local,
    Network,
}

#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct Selection {
    pub principal: String, // host-minted UI handle, not registration ID
    pub label: String,
    pub location: Location,
    pub protocol: Protocol,
    pub mode: Mode,
}
pub struct AuthorizedText {
    /// Exact output reference from the authorized TaskView.
    pub output: OutputView,
    /// Host must authenticate actual stored bytes/digest/format, disclosure
    /// and current owner/session before materializing this content.
    pub content: String,
}
pub struct TaskPresentation {
    /// Private exact binding from the Engine projection; never serialized.
    pub task: TaskView,
    pub handle: String,
    pub profile: String,
    pub label: String,
    /// Only host-authorized text of the exact original TaskBinding objective.
    pub objective: Option<String>,
    pub result: Option<AuthorizedText>,
    /// Host-authenticated, correlated typed failure, never arbitrary text.
    pub error: Option<Failure>,
}
pub struct Presentation {
    pub scope: Scope,
    pub registration: String, // private, authenticated original selection
    pub handle: String,
    pub attempt: String,
    pub selection: Selection,
    pub tasks: Vec<TaskPresentation>,
    /// Additional live owner/session/start authorization from host;
    /// does not override any unresolved effect/task or history-only state.
    pub may_start: bool,
}
/// Proposed privileged LOXI40 display boundary, not an existing transport.
/// Authenticate the exact stored UI binding (scope, start attempt, registration,
/// selected protocol/mode, opaque handles, task/profile mapping), current
/// disclosure of every output field, including labels, objective, typed errors
/// and final answer. No caller-supplied mapping, log string or lookup by model
/// name. Verify actual output bytes against AI/Core before returning content.
/// A denied or absent disclosure gate fails the entire projection.
pub trait DisplayAuthority {
    fn authorize_projection(&mut self, scope: &Scope, view: &MissionView) -> Result<Presentation>;
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskProjection {
    handle: String,
    profile: String,
    label: String,
    location: Location,
    objective: Option<String>,
    state: TaskState,
    result: Option<String>,
    error: Option<Failure>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MissionProjection {
    handle: String,
    attempt: String,
    selection: Selection,
    revision: u64,
    phase: Phase,
    answer: Option<String>,
    tasks: Vec<TaskProjection>,
    open_effects: usize,
    unknown_effects: usize,
    error: Option<Failure>,
    start_allowed: bool,
}
fn token(value: &str) -> bool {
    (16..=128).contains(&value.len())
        && value
            .bytes()
            .all(|v| v.is_ascii_alphanumeric() || b"_-".contains(&v))
}
fn handle(value: &str) -> bool {
    token(value) && value.starts_with("ui_")
}
fn text(value: &str, max: usize, empty: bool) -> bool {
    value.encode_utf16().count() <= max
        && !value.contains('\0')
        && (empty || !value.trim().is_empty())
}
fn terminal(s: TaskState) -> bool {
    matches!(
        s,
        TaskState::Rejected
            | TaskState::Completed
            | TaskState::Partial
            | TaskState::Failed
            | TaskState::Cancelled
    )
}
fn validate_selection(selection: &Selection) -> bool {
    handle(&selection.principal)
        && text(&selection.label, 192, false)
        && (selection.mode == Mode::Network || selection.location == Location::Local)
}

pub struct UiCoordinator {
    engine: Engine,
    scope: Scope,
    selection: Option<(PrincipalSelection, bool)>,
}
impl UiCoordinator {
    /// Host supplies the actual approved MissionSpec from frozen user consent.
    /// No UI model name or UI handle is treated as a registration or a grant.
    pub fn create(spec: MissionSpec, host: &mut impl Host) -> Result<Self> {
        let scope = spec.scope.clone();
        let selection = Some((spec.principal.clone(), spec.allow_network));
        let engine = Engine::create(spec, host)?;
        Ok(Self {
            engine,
            scope,
            selection,
        })
    }
    /// Exact authenticated historical scope; no create on missing record.
    pub fn restore(scope: &Scope, host: &mut impl Host) -> Result<Self> {
        Ok(Self {
            engine: Engine::restore(scope, host)?,
            scope: scope.clone(),
            selection: None,
        })
    }
    /// Privileged driver uses the actual Coordinator's advance/ready/dispatch/
    /// receive/tick/cancel. No duplicate decision logic or automatic loops.
    pub fn advance(&mut self, host: &mut impl Host) -> Result<EffectKey> {
        self.engine.advance(host)
    }
    pub fn ready(&self, host: &mut impl Host) -> Result<Vec<EffectKey>> {
        self.engine.ready(host)
    }
    pub fn dispatch(&mut self, key: &EffectKey, host: &mut impl Host) -> Result<EffectState> {
        self.engine.dispatch(key, host)
    }
    pub fn receive(
        &mut self,
        key: &EffectKey,
        outcome: &Outcome,
        host: &mut impl Host,
    ) -> Result<EffectState> {
        self.engine.receive(key, outcome, host)
    }
    pub fn cancel(&mut self, host: &mut impl Host) -> Result<()> {
        self.engine.cancel(host)
    }
    pub fn tick(&mut self, host: &mut impl Host) -> Result<()> {
        self.engine.tick(host)
    }
    pub fn project(&self, host: &mut (impl Host + DisplayAuthority)) -> Result<MissionProjection> {
        let view = self.engine.inspect(host)?;
        let metadata = host.authorize_projection(&self.scope, &view)?;
        project(&self.scope, self.selection.as_ref(), view, metadata)
    }
}

fn project(
    scope: &Scope,
    selected: Option<&(PrincipalSelection, bool)>,
    view: MissionView,
    metadata: Presentation,
) -> Result<MissionProjection> {
    if &metadata.scope != scope
        || !handle(&metadata.handle)
        || !token(&metadata.attempt)
        || !validate_selection(&metadata.selection)
        || view.revision == 0
        || view.revision > 9_007_199_254_740_991
        || metadata.tasks.len() != view.tasks.len()
        || view.answer.as_ref().is_some_and(|a| !text(a, 65536, false))
    {
        return Err(Error::Correlation);
    }
    if let Some((s, network)) = selected {
        if metadata.registration != s.registration
            || metadata.selection.location != s.location
            || metadata.selection.protocol != s.protocol
            || (metadata.selection.mode == Mode::Network) != *network
        {
            return Err(Error::Correlation);
        }
    } else if view.phase != Phase::RecoveryOnly {
        return Err(Error::RecoveryOnly);
    }
    let mut tasks = Vec::new();
    for t in &view.tasks {
        let m = metadata
            .tasks
            .iter()
            .find(|m| m.task == *t)
            .ok_or(Error::Correlation)?;
        let location = if t.target.local() {
            Location::Local
        } else {
            Location::Remote
        };
        if !handle(&m.handle)
            || !handle(&m.profile)
            || !text(&m.label, 192, false)
            || (metadata.selection.mode == Mode::Local && location != Location::Local)
            || m.objective.as_ref().is_some_and(|v| !text(v, 2000, false))
            || metadata.tasks.iter().any(|p| {
                p.task.task_id != t.task_id
                    && (p.handle == m.handle
                        || ((p.task.target == t.target) != (p.profile == m.profile)))
            })
        {
            return Err(Error::Correlation);
        }
        let result = match &m.result {
            Some(r) => {
                if !matches!(t.state, TaskState::Completed | TaskState::Partial)
                    || !t.outputs.contains(&r.output)
                    || r.output.media_type != "text/plain"
                    || r.output.bytes != r.content.len() as u64
                    || !text(&r.content, 65536, true)
                {
                    return Err(Error::Correlation);
                }
                Some(r.content.clone())
            }
            None => None,
        };
        tasks.push(TaskProjection {
            handle: m.handle.clone(),
            profile: m.profile.clone(),
            label: m.label.clone(),
            location,
            objective: m.objective.clone(),
            state: t.state,
            result,
            error: m.error,
        });
    }
    let open_effects = view
        .effects
        .iter()
        .filter(|r| {
            matches!(
                r.state,
                EffectState::Ready | EffectState::Issued | EffectState::Waiting
            )
        })
        .count();
    let unknown_effects = view
        .effects
        .iter()
        .filter(|r| r.state == EffectState::Unknown)
        .count();
    let error = view.effects.iter().rev().find_map(|r| match r.observation {
        Some(Observation::Failure { code }) => Some(code),
        _ => None,
    });
    let start_allowed = metadata.may_start
        && matches!(
            view.phase,
            Phase::Answered | Phase::Failed | Phase::Cancelled | Phase::Expired
        )
        && open_effects == 0
        && unknown_effects == 0
        && view.tasks.iter().all(|t| terminal(t.state));
    Ok(MissionProjection {
        handle: metadata.handle,
        attempt: metadata.attempt,
        selection: metadata.selection,
        revision: view.revision,
        phase: view.phase,
        answer: view.answer,
        tasks,
        open_effects,
        unknown_effects,
        error,
        start_allowed,
    })
}
