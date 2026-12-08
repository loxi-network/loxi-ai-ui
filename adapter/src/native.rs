//! D1 privileged native composition. No browser transport, production
//! authority, second Engine, listener, scheduler or credential implementation.
use super::*;
use coordinator::{
    ai, core as c, hex, parse_digest, Access, AiFrame, Binding, Clock, CoreFrame, Effect,
    EffectView, Executor, LocalChoice, Target, TaskBinding, TaskProgress, MAX_SNAPSHOT_BYTES,
};
use loxi_ai_native_host::{
    principal, Anchor, Authority, EdgeAuthorization, NativeMission, OpenMode,
};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    rc::Rc,
};

const MAX_NONCES: usize = 4096;
const MAX_ALIASES: usize = 4096;
// Exact pinned MissionSpec::validate bound, not a catalogue-size limit.
const MAX_LOCAL_CHOICES: usize = 32;
const SAFE_INT: u64 = 9_007_199_254_740_991;

#[derive(Clone, PartialEq, Eq)]
pub struct Session {
    pub alias: String,
    pub owner: c::Owner,
    /// Canonical original authenticated session digest, not the UI alias.
    pub identity: String,
}
impl Session {
    fn validate(&self) -> Result<()> {
        self.owner.validate()?;
        if !handle(&self.alias) || hex(&parse_digest(&self.identity)?.0) != self.identity {
            return Err(Error::Invalid);
        }
        Ok(())
    }
    fn bind(&self, scope: &Scope) -> Result<()> {
        if scope.owner.0 != self.owner || scope.session != self.identity {
            return Err(Error::Correlation);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    Available,
    Unavailable,
    Unknown,
}

/// Private registry mapping; only the public fields are projected.
#[derive(Clone, PartialEq, Eq)]
pub struct PrincipalEntry {
    pub handle: String,
    pub label: String,
    pub location: Location,
    pub protocols: Vec<Protocol>,
    pub availability: Availability,
    pub registration: String,
    /// Remote B1 exact immutable registry binding; no URL or credentials.
    pub provider: Option<ProviderIdentity>,
}
#[derive(Clone, PartialEq, Eq)]
pub struct ProviderIdentity {
    pub model: String,
    pub endpoint_binding: [u8; 32],
}
#[derive(Clone, PartialEq, Eq)]
pub struct ProfileEntry {
    pub handle: String,
    pub label: String,
    pub availability: Availability,
    pub target: Target,
    pub descriptor: AiFrame<ai::ProfileDescriptor>,
}
#[derive(Clone, PartialEq, Eq)]
pub struct Catalogue {
    pub handle: String,
    pub mode: Mode,
    pub expires_at: u64,
    pub principals: Vec<PrincipalEntry>,
    pub profiles: Vec<ProfileEntry>,
}
fn private_token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}
fn location(target: &Target) -> Location {
    if target.local() {
        Location::Local
    } else {
        Location::Remote
    }
}
impl Catalogue {
    fn validate(&self, mode: Mode) -> Result<()> {
        if self.mode != mode
            || !handle(&self.handle)
            || self.expires_at == 0
            || self.expires_at > SAFE_INT
            || self.principals.len() > 64
            || self.profiles.len() > 64
        {
            return Err(Error::Invalid);
        }
        let mut aliases = BTreeSet::from([self.handle.as_str()]);
        let mut registrations = BTreeSet::new();
        let mut local_aliases = BTreeSet::new();
        for p in &self.principals {
            if !handle(&p.handle)
                || !aliases.insert(&p.handle)
                || !text(&p.label, 192, false)
                || !private_token(&p.registration)
                || !registrations.insert(&p.registration)
                || p.protocols.is_empty()
                || p.protocols.len() > 2
                || (p.protocols.len() == 2 && p.protocols[0] == p.protocols[1])
                || (mode == Mode::Local && p.location != Location::Local)
                || (p.location == Location::Remote) != p.provider.is_some()
                || p.provider.as_ref().is_some_and(|x| {
                    x.endpoint_binding == [0; 32]
                        || x.model.is_empty()
                        || x.model.len() > 256
                        || x.model.chars().any(|c| c.is_whitespace() || c.is_control())
                })
            {
                return Err(Error::Correlation);
            }
        }
        for (i, p) in self.profiles.iter().enumerate() {
            if !handle(&p.handle)
                || !aliases.insert(&p.handle)
                || !text(&p.label, 192, false)
                || (mode == Mode::Local && !p.target.local())
                || p.target.profile() != hex(&p.descriptor.0.reference()?.identity.0)
                || self.profiles[..i].iter().any(|old| old.target == p.target)
            {
                return Err(Error::Correlation);
            }
            p.descriptor.0.public_projection()?;
            if let Target::Local { alias, .. } = &p.target {
                if !private_token(alias) || !local_aliases.insert(alias) {
                    return Err(Error::Conflict);
                }
            }
        }
        Ok(())
    }
    fn project(&self) -> CatalogueProjection {
        CatalogueProjection {
            handle: self.handle.clone(),
            mode: self.mode,
            expires_at: self.expires_at,
            principals: self
                .principals
                .iter()
                .map(|p| PrincipalProjection {
                    handle: p.handle.clone(),
                    label: p.label.clone(),
                    location: p.location,
                    protocols: p.protocols.clone(),
                    availability: p.availability,
                })
                .collect(),
            profiles: self
                .profiles
                .iter()
                .map(|p| ProfileProjection {
                    handle: p.handle.clone(),
                    label: p.label.clone(),
                    location: location(&p.target),
                    availability: p.availability,
                    price: None,
                })
                .collect(),
        }
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogueProjection {
    handle: String,
    mode: Mode,
    expires_at: u64,
    principals: Vec<PrincipalProjection>,
    profiles: Vec<ProfileProjection>,
}
#[derive(Serialize)]
struct PrincipalProjection {
    handle: String,
    label: String,
    location: Location,
    protocols: Vec<Protocol>,
    availability: Availability,
}
#[derive(Serialize)]
struct ProfileProjection {
    handle: String,
    label: String,
    location: Location,
    availability: Availability,
    price: Option<()>,
}

#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Permissions {
    pub network: bool,
    pub delegation: bool,
    pub local_delegation: bool,
    pub async_tasks: bool,
    pub mailbox: bool,
    pub result_inputs: bool,
}
#[derive(Clone, PartialEq, Eq)]
pub struct Configuration {
    pub catalogue: String,
    pub selection: Selection,
    pub preferences: String,
    pub permissions: Permissions,
    pub allowed_profiles: Option<Vec<String>>,
}
impl Configuration {
    fn validate<'a>(&self, cat: &'a Catalogue) -> Result<&'a PrincipalEntry> {
        cat.validate(self.selection.mode)?;
        let p = &self.permissions;
        if self.catalogue != cat.handle
            || !validate_selection(&self.selection)
            || !text(&self.preferences, 2000, true)
            || p.network != (cat.mode == Mode::Network)
            || (!p.delegation
                && (p.local_delegation
                    || p.async_tasks
                    || p.mailbox
                    || p.result_inputs
                    || self.allowed_profiles.as_deref() != Some(&[])))
            || (p.mailbox && !p.async_tasks)
            || (p.delegation && self.selection.location == Location::Local && !p.local_delegation)
        {
            return Err(Error::Unauthorized);
        }
        let principal = cat
            .principals
            .iter()
            .find(|v| v.handle == self.selection.principal)
            .ok_or(Error::Correlation)?;
        if principal.label != self.selection.label
            || principal.location != self.selection.location
            || !principal.protocols.contains(&self.selection.protocol)
            || principal.availability != Availability::Available
        {
            return Err(Error::Unauthorized);
        }
        if let Some(allowed) = &self.allowed_profiles {
            if allowed.len() > 64
                || allowed.iter().collect::<BTreeSet<_>>().len() != allowed.len()
                || allowed.iter().any(|alias| {
                    !cat.profiles
                        .iter()
                        .any(|q| &q.handle == alias && self.permits_location(&q.target))
                })
            {
                return Err(Error::Unauthorized);
            }
        }
        if self.local_choices(cat).len() > MAX_LOCAL_CHOICES {
            return Err(Error::Limit);
        }
        Ok(principal)
    }
    fn permits_location(&self, target: &Target) -> bool {
        self.permissions.delegation
            && if target.local() {
                self.permissions.local_delegation
            } else {
                self.permissions.network
            }
    }
    fn permits_target(&self, cat: &Catalogue, target: &Target) -> bool {
        self.permits_location(target)
            && match &self.allowed_profiles {
                Some(a) => cat
                    .profiles
                    .iter()
                    .any(|p| p.target == *target && a.contains(&p.handle)),
                None => !target.local() || cat.profiles.iter().any(|p| p.target == *target),
            }
    }
    fn local_choices(&self, cat: &Catalogue) -> Vec<LocalChoice> {
        cat.profiles
            .iter()
            .filter_map(|p| match &p.target {
                Target::Local { alias, .. } if self.permits_target(cat, &p.target) => {
                    Some(LocalChoice {
                        alias: alias.clone(),
                        descriptor: p.descriptor.clone(),
                    })
                }
                _ => None,
            })
            .collect()
    }
    fn profile_ids(&self, cat: &Catalogue) -> Option<Vec<String>> {
        self.allowed_profiles.as_ref().map(|a| {
            cat.profiles
                .iter()
                .filter(|p| a.contains(&p.handle))
                .map(|p| p.target.profile().to_owned())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect()
        })
    }
}

/// Typed in-process equivalent of the existing UI commands. A browser
/// decoder/transport is NOT provided. No caller supplies a private scope,
/// registry ID, root, credentials or arbitrary input refs.
pub struct Request {
    pub version: u8,
    pub session: String,
    pub request: String,
    pub command: Command,
}
pub enum Command {
    Bootstrap,
    Catalogue {
        mode: Mode,
        network_consent: bool,
    },
    Start {
        config: Configuration,
        prompt: String,
    },
    Inspect {
        mission: String,
        attempt: String,
    },
    Cancel {
        mission: String,
        attempt: String,
    },
    Restore {
        mission: Option<String>,
        attempt: Option<String>,
    },
}
#[derive(Serialize)]
pub struct Reply {
    version: u8,
    session: String,
    request: String,
    #[serde(flatten)]
    body: ReplyBody,
}
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ReplyBody {
    Idle,
    Catalogue { catalogue: CatalogueProjection },
    Mission { mission: MissionProjection },
    Error { code: &'static str },
}
fn error_code(e: Error) -> &'static str {
    match e {
        Error::Invalid => "invalid",
        Error::Limit => "limit",
        Error::Correlation => "correlation",
        Error::Conflict => "conflict",
        Error::Unauthorized => "unauthorized",
        Error::Stale => "stale",
        Error::Busy => "busy",
        Error::Uncertain => "uncertain",
        Error::Unsupported => "unsupported",
        Error::RecoveryOnly => "recovery_only",
        Error::Persistence => "persistence",
        Error::Contract => "contract",
    }
}

/// Authenticated privately frozen original binding. The real session
/// authority must durably retain this exact mapping before NativeMission
/// create, including ambiguous attempts across tabs/processes/restarts.
#[derive(Clone, PartialEq, Eq)]
pub struct MissionBinding {
    pub session: Session,
    pub handle: String,
    pub attempt: String,
    pub config: Configuration,
    pub catalogue: Catalogue,
    pub spec: MissionSpec,
}
impl MissionBinding {
    fn validate(&self, session: &Session) -> Result<()> {
        if &self.session != session
            || !handle(&self.handle)
            || !token(&self.attempt)
            || self.handle == session.alias
            || self.handle == self.catalogue.handle
            || self
                .catalogue
                .principals
                .iter()
                .any(|p| p.handle == self.handle)
            || self
                .catalogue
                .profiles
                .iter()
                .any(|p| p.handle == self.handle)
        {
            return Err(Error::Correlation);
        }
        session.bind(&self.spec.scope)?;
        let p = self.config.validate(&self.catalogue)?;
        let spec = &self.spec;
        let permissions = &self.config.permissions;
        if spec.principal
            != (PrincipalSelection {
                registration: p.registration.clone(),
                location: p.location,
                protocol: self.config.selection.protocol,
            })
            || spec.allow_network != permissions.network
            || spec.allow_delegation != permissions.delegation
            || spec.allow_async != permissions.async_tasks
            || spec.allow_mailbox != permissions.mailbox
            || spec.allow_result_inputs != permissions.result_inputs
            || spec.preferences != self.config.preferences
            || spec.allowed_profiles != self.config.profile_ids(&self.catalogue)
            || spec.local_choices != self.config.local_choices(&self.catalogue)
            || spec.principal_context.len() != 1
            || !spec.allowed_inputs.is_empty()
            || !private_token(&spec.scope.mission)
            || spec.deadline_ms == 0
        {
            return Err(Error::Correlation);
        }
        ai::PayloadFormat::TextPlain.validate_ref(&spec.principal_context[0].0)?;
        Ok(())
    }
    fn matches(&self, mission: &str, attempt: &str) -> bool {
        self.handle == mission && self.attempt == attempt
    }
}
pub struct StartMaterial {
    pub scope: Scope,
    pub handle: String,
    pub prompt: c::PayloadRef,
    pub network_filter: AiFrame<ai::ProfileFilter>,
    pub allowed_selectors: Option<Vec<String>>,
    pub resources: CoreFrame<c::ResourceBounds>,
    pub deadline_ms: u64,
}
pub struct Open<A, P> {
    pub anchor: A,
    pub policy: P,
    pub provider: Option<(principal::Registration, Box<dyn principal::ProviderGate>)>,
}
pub enum Bootstrap<A, P> {
    /// Positive authenticated durable session custody, never a missing row.
    Idle,
    History {
        binding: MissionBinding,
        open: Open<A, P>,
    },
}
/// Trusted session/catalogue/attempt authority, NOT a default implementation.
/// All methods called only inside with_request. Authenticate actual owner,
/// fresh request/gesture/consent, no-egress for local commands, durable
/// nonce/alias/attempt mappings and single-writer session custody. Hold the
/// current serialization boundary through callback and authorized native
/// reply creation. Actual external reply egress needs a transport-specific
/// live guard; this in-process seam is not that transport. Never
/// infer virgin/settled from missing rows or allow a second start after loss.
pub trait SessionGate<A: Anchor, P: NativePolicy> {
    fn with_request(
        &mut self,
        session: &Session,
        request: &Request,
        operation: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<()>;
    fn bootstrap(&mut self, session: &Session) -> Result<Bootstrap<A, P>>;
    fn catalogue(&mut self, session: &Session, mode: Mode) -> Result<Catalogue>;
    fn now(&mut self) -> Result<u64>;
    /// Positively verify new admission custody (including settled prior
    /// mission, if any). Durably reserve exact attempt/config and authorized
    /// prompt identity BEFORE any materialization/effect. Return exact ref.
    /// Error/lost response must retain the attempt and block replay.
    fn prepare_start(
        &mut self,
        session: &Session,
        attempt: &str,
        config: &Configuration,
        cat: &Catalogue,
        prompt: &str,
        previous: Option<&MissionBinding>,
    ) -> Result<StartMaterial>;
    /// Durably bind exact original scope/spec/UI attempt and session
    /// mappings, verify actual prompt bytes/ref/current consent/custody.
    /// Only then furnish independent Anchor and NativePolicy.
    fn bind_start(&mut self, binding: &MissionBinding) -> Result<Open<A, P>>;
    /// Authenticate original durable mapping even when only attempt is
    /// known. Fence previous writer only with independent authority.
    fn restore(
        &mut self,
        session: &Session,
        mission: Option<&str>,
        attempt: Option<&str>,
    ) -> Result<(MissionBinding, Open<A, P>)>;
    /// Current exact live command authorization (including separate cancel
    /// control). Never interpret a matching handle as a grant.
    fn authorize_mission(&mut self, binding: &MissionBinding, command: &Command) -> Result<()>;
}

pub struct OriginalTask {
    pub binding: TaskBinding,
    pub state: TaskState,
    pub original: Option<Binding>,
    pub terminal: Option<TaskProgress>,
}
impl OriginalTask {
    fn outputs(&self) -> Result<&[ai::ResultOutput]> {
        if !matches!(self.state, TaskState::Completed | TaskState::Partial) {
            return Ok(&[]);
        }
        let b = &self.binding;
        let report = match (&self.original, &self.terminal) {
            (
                Some(Binding::Local {
                    invocation: original,
                }),
                Some(TaskProgress::LocalStopped {
                    invocation,
                    evidence,
                    report,
                }),
            ) if original == invocation && b.args.target.local() => {
                parse_digest(invocation)?;
                parse_digest(evidence)?;
                &report.0
            }
            (
                Some(Binding::Network { hold: original }),
                Some(TaskProgress::NetworkAck {
                    hold,
                    ack,
                    receipt,
                    report: Some(report),
                }),
            ) if original == hold && !b.args.target.local() => {
                let proof = c::ReleaseProof::Ack(ack.0.clone());
                proof.matches_hold(&hold.0)?;
                receipt.0.matches_proof(&proof)?;
                report.0.bind_success_ack(
                    &ack.0,
                    &b.request.0,
                    &b.descriptor.0,
                    &b.parameters.0,
                )?;
                &report.0
            }
            _ => return Err(Error::Correlation),
        };
        report.bind(&b.request.0, &b.descriptor.0, &b.parameters.0)?;
        if !matches!(
            (self.state, report.status),
            (TaskState::Completed, ai::ResultStatus::Completed)
                | (TaskState::Partial, ai::ResultStatus::Partial)
        ) {
            return Err(Error::Correlation);
        }
        Ok(&report.outputs.0)
    }
    fn bind_view(&self, view: &TaskView) -> Result<()> {
        if self.binding.args.task_id != view.task_id
            || self.binding.args.target != view.target
            || self.state != view.state
        {
            return Err(Error::Correlation);
        }
        let expected = self
            .outputs()?
            .iter()
            .map(|o| {
                Ok(OutputView {
                    id: hex(&o.payload.id.0),
                    media_type: ai::PayloadFormat::from_schema(&o.payload.schema)?
                        .media_type()
                        .into(),
                    bytes: o.payload.bytes,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        if expected != view.outputs {
            return Err(Error::Correlation);
        }
        Ok(())
    }
}
pub struct Materialized {
    pub task_id: String,
    pub reference: c::PayloadRef,
    pub bytes: Vec<u8>,
}
pub struct NativePresentation {
    /// Reuse approved projection metadata. result MUST be None here: it
    /// is populated solely from a full verified original reference below.
    pub metadata: Presentation,
    pub materialized: Vec<Materialized>,
}
/// Independent live display gate in addition to native Authority. Called
/// inside NativeHost's current anchor guard, using exact committed original
/// task records and current view. Authenticate complete original report,
/// source, disposition, current owner/session/data/privacy, actual read
/// bytes and alias continuity before materializing anything. Return None
/// by omitting materialization; no global output lookup or inferred grant.
pub trait NativePolicy: Authority {
    fn authorize_presentation(
        &mut self,
        binding: &MissionBinding,
        view: &MissionView,
        originals: &[OriginalTask],
    ) -> Result<NativePresentation>;
}

// Read-only subset of the exact pinned private snapshot (same approach as
// B1). Never construct, mutate, repair or interpret Engine transitions.
#[derive(Deserialize)]
struct Snapshot {
    version: u8,
    revision: u64,
    spec: MissionSpec,
    phase: Phase,
    answer: Option<String>,
    tasks: Vec<SnapshotTask>,
    effects: Vec<SnapshotEffect>,
}
#[derive(Deserialize)]
struct SnapshotEffect {
    sequence: u32,
    effect: Effect,
    state: EffectState,
    observation: Option<Observation>,
}
#[derive(Deserialize)]
struct SnapshotTask {
    binding: TaskBinding,
    state: TaskState,
    original: Option<Binding>,
    terminal: Option<TaskProgress>,
}
type Sink = Rc<RefCell<Option<MissionProjection>>>;
type Aliases = Rc<RefCell<BTreeMap<String, AliasIdentity>>>;
fn bind_alias(
    aliases: &mut BTreeMap<String, AliasIdentity>,
    session: &Session,
    alias: &str,
    identity: AliasIdentity,
) -> Result<()> {
    if !handle(alias)
        || alias == session.alias
        || aliases.get(alias).is_some_and(|old| old != &identity)
        || aliases
            .iter()
            .any(|(a, old)| a != alias && old.conflicts(&identity))
    {
        return Err(Error::Conflict);
    }
    if !aliases.contains_key(alias) && aliases.len() >= MAX_ALIASES {
        return Err(Error::Limit);
    }
    aliases.insert(alias.to_owned(), identity);
    Ok(())
}
struct Wrapped<P> {
    policy: P,
    binding: MissionBinding,
    snapshot: Option<Snapshot>,
    sink: Sink,
    // Across this native session, no alias substitution; the real durable
    // gate owns cross-process/restart continuity.
    aliases: Aliases,
}
impl<P: NativePolicy> Wrapped<P> {
    fn new(policy: P, binding: MissionBinding, sink: Sink, aliases: Aliases) -> Self {
        Self {
            policy,
            binding,
            snapshot: None,
            sink,
            aliases,
        }
    }
    fn check(&self, spec: &MissionSpec) -> Result<()> {
        if *spec != self.binding.spec {
            return Err(Error::Correlation);
        }
        Ok(())
    }
}
impl<P: NativePolicy> Authority for Wrapped<P> {
    fn authorize_open(&mut self, scope: &Scope, mode: OpenMode) -> Result<()> {
        if scope != &self.binding.spec.scope {
            return Err(Error::Correlation);
        }
        self.policy.authorize_open(scope, mode)
    }
    fn authorize(&mut self, spec: &MissionSpec, access: Access) -> Result<Clock> {
        self.check(spec)?;
        self.policy.authorize(spec, access)
    }
    fn with_snapshot(
        &mut self,
        spec: &MissionSpec,
        expected: Option<u64>,
        revision: u64,
        bytes: &[u8],
        persist: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        self.snapshot = None;
        *self.sink.borrow_mut() = None;
        self.check(spec)?;
        if bytes.is_empty() || bytes.len() > MAX_SNAPSHOT_BYTES {
            return Err(Error::Limit);
        }
        let next: Snapshot = serde_json::from_slice(bytes).map_err(|_| Error::Persistence)?;
        if next.version != 1
            || next.revision != revision
            || next.spec != *spec
            || next.tasks.len() > coordinator::MAX_TASKS
            || next.effects.len() > coordinator::MAX_EFFECTS
        {
            return Err(Error::Correlation);
        }
        let mut result = None;
        self.policy
            .with_snapshot(spec, expected, revision, bytes, || {
                let r = persist();
                result = Some(r);
                r
            })?;
        result.ok_or(Error::Persistence)??;
        // This exact byte snapshot was committed/read back by NativeHost.
        // No separate durable store. Engine always persists RecoveryOnly
        // on restore before exposing a view.
        self.snapshot = Some(next);
        Ok(())
    }
    fn with_effect(
        &mut self,
        view: &EffectView<'_>,
        operation: impl FnOnce(&mut dyn Executor, EdgeAuthorization) -> Result<()>,
    ) -> Result<()> {
        self.check(view.spec)?;
        if view.key.scope != self.binding.spec.scope
            || view.task.is_some_and(|t| {
                !self
                    .binding
                    .config
                    .permits_target(&self.binding.catalogue, &t.args.target)
            })
        {
            return Err(Error::Unauthorized);
        }
        self.policy.with_effect(view, operation)
    }
    fn verify_result(&mut self, view: &EffectView<'_>, outcome: &Outcome) -> Result<Clock> {
        self.check(view.spec)?;
        if view.key.scope != self.binding.spec.scope {
            return Err(Error::Correlation);
        }
        self.policy.verify_result(view, outcome)
    }
    fn authorize_view(&mut self, spec: &MissionSpec, view: &MissionView) -> Result<()> {
        self.check(spec)?;
        *self.sink.borrow_mut() = None;
        self.policy.authorize_view(spec, view)?;
        let snapshot = self.snapshot.as_ref().ok_or(Error::Persistence)?;
        if snapshot.revision != view.revision
            || snapshot.phase != view.phase
            || snapshot.answer != view.answer
            || snapshot.tasks.len() != view.tasks.len()
            || snapshot.effects.len() != view.effects.len()
        {
            return Err(Error::Correlation);
        }
        for (original, visible) in snapshot.effects.iter().zip(&view.effects) {
            let call = match &original.effect {
                Effect::Action { call } => Some(&call.id),
                _ => None,
            };
            if original.sequence != visible.sequence
                || original.state != visible.state
                || original.observation != visible.observation
                || call != visible.call_id.as_ref()
            {
                return Err(Error::Correlation);
            }
        }
        let originals: Vec<OriginalTask> = snapshot
            .tasks
            .iter()
            .map(|t| OriginalTask {
                binding: t.binding.clone(),
                state: t.state,
                original: t.original.clone(),
                terminal: t.terminal.clone(),
            })
            .collect();
        for (original, task) in originals.iter().zip(&view.tasks) {
            original.bind_view(task)?;
        }
        let NativePresentation {
            mut metadata,
            materialized,
        } = self
            .policy
            .authorize_presentation(&self.binding, view, &originals)?;
        if metadata.scope != spec.scope
            || metadata.handle != self.binding.handle
            || metadata.attempt != self.binding.attempt
            || metadata.registration != spec.principal.registration
            || metadata.selection != self.binding.config.selection
            || metadata.tasks.len() != view.tasks.len()
            || materialized.len() > view.tasks.len()
        {
            return Err(Error::Correlation);
        }
        let mut aliases = self.aliases.borrow().clone();
        for (m, original) in metadata.tasks.iter_mut().zip(&originals) {
            let t = &m.task;
            original.bind_view(t)?;
            if m.result.is_some()
                || !self
                    .binding
                    .config
                    .permits_target(&self.binding.catalogue, &t.target)
                || m.objective
                    .as_ref()
                    .is_some_and(|o| o != &original.binding.args.objective)
            {
                return Err(Error::Correlation);
            }
            if let Some(p) = self
                .binding
                .catalogue
                .profiles
                .iter()
                .find(|p| p.target == t.target)
            {
                if m.profile != p.handle || m.label != p.label {
                    return Err(Error::Correlation);
                }
            } else if t.target.local() || self.binding.config.allowed_profiles.is_some() {
                return Err(Error::Unauthorized);
            }
            bind_alias(
                &mut aliases,
                &self.binding.session,
                &m.profile,
                AliasIdentity::Profile(t.target.clone()),
            )?;
            bind_alias(
                &mut aliases,
                &self.binding.session,
                &m.handle,
                AliasIdentity::Task(spec.scope.clone(), t.task_id.clone()),
            )?;
            let mut matches = materialized.iter().filter(|r| r.task_id == t.task_id);
            if let Some(r) = matches.next() {
                if matches.next().is_some() || r.bytes.len() > 65536 {
                    return Err(Error::Limit);
                }
                let output = original
                    .outputs()?
                    .iter()
                    .find(|o| o.payload == r.reference)
                    .ok_or(Error::Correlation)?;
                output.verify_bytes(&r.bytes)?;
                let public = t
                    .outputs
                    .iter()
                    .find(|o| o.id == hex(&r.reference.id.0))
                    .ok_or(Error::Correlation)?;
                let content = String::from_utf8(r.bytes.clone()).map_err(|_| Error::Invalid)?;
                m.result = Some(AuthorizedText {
                    output: public.clone(),
                    content,
                });
            }
        }
        if materialized
            .iter()
            .any(|r| !metadata.tasks.iter().any(|m| m.task.task_id == r.task_id))
        {
            return Err(Error::Correlation);
        }
        // Only trusted current view produced by NativeMission is projected.
        // Construct a detached copy without reinterpreting any state.
        let copy = MissionView {
            phase: view.phase,
            answer: view.answer.clone(),
            revision: view.revision,
            tasks: view.tasks.clone(),
            effects: view
                .effects
                .iter()
                .map(|e| coordinator::EffectSummary {
                    sequence: e.sequence,
                    state: e.state,
                    call_id: e.call_id.clone(),
                    observation: e.observation.clone(),
                })
                .collect(),
        };
        let selection = (spec.principal.clone(), spec.allow_network);
        let projection = project(&spec.scope, Some(&selection), copy, metadata)?;
        *self.aliases.borrow_mut() = aliases;
        *self.sink.borrow_mut() = Some(projection);
        Ok(())
    }
}

struct Active<A: Anchor, P: NativePolicy> {
    binding: MissionBinding,
    mission: NativeMission<A, Wrapped<P>>,
    sink: Sink,
    history: bool,
    // Only private consistency metadata, never cached authorized text.
    projection_stamp: Option<ProjectionStamp>,
}
struct ProjectionStamp {
    revision: u64,
    digest: c::Digest,
    results: BTreeSet<String>,
    objectives: BTreeSet<String>,
}
impl ProjectionStamp {
    fn from_projection(p: &MissionProjection) -> Result<Self> {
        let bytes = serde_json::to_vec(p).map_err(|_| Error::Invalid)?;
        Ok(Self {
            revision: p.revision,
            digest: ai::content_digest(&bytes),
            results: p
                .tasks
                .iter()
                .filter(|t| t.result.is_some())
                .map(|t| t.handle.clone())
                .collect(),
            objectives: p
                .tasks
                .iter()
                .filter(|t| t.objective.is_some())
                .map(|t| t.handle.clone())
                .collect(),
        })
    }
    fn check(&self, next: &Self) -> Result<()> {
        if next.revision < self.revision {
            return Err(Error::Correlation);
        }
        // A change in disclosure/admission is not an Engine transition.
        // No same-revision widening or narrowing, and no reuse of old text.
        // Withdrawal of previously disclosed task data is denial even if
        // the Engine independently advanced in the meantime.
        if (next.revision == self.revision && next.digest != self.digest)
            || !self.results.is_subset(&next.results)
            || !self.objectives.is_subset(&next.objectives)
        {
            return Err(Error::Unauthorized);
        }
        Ok(())
    }
}
impl<A: Anchor, P: NativePolicy> Active<A, P> {
    fn open(
        root: &std::path::Path,
        binding: MissionBinding,
        open: Open<A, P>,
        history: bool,
        aliases: Aliases,
    ) -> Result<Self> {
        let sink = Rc::new(RefCell::new(None));
        let wrapped = Wrapped::new(open.policy, binding.clone(), sink.clone(), aliases);
        let mission = if history {
            if open.provider.is_some() {
                return Err(Error::RecoveryOnly);
            }
            NativeMission::restore(root, &binding.spec.scope, open.anchor, wrapped)?
        } else {
            let p = binding.config.validate(&binding.catalogue)?;
            match (&p.provider, open.provider) {
                (Some(expected), Some((registration, gate)))
                    if registration.selection == binding.spec.principal
                        && registration.model == expected.model
                        && registration.endpoint_binding == expected.endpoint_binding =>
                {
                    NativeMission::create_with_principal_provider(
                        root,
                        binding.spec.clone(),
                        open.anchor,
                        wrapped,
                        registration,
                        gate,
                    )?
                }
                (None, None) => {
                    NativeMission::create(root, binding.spec.clone(), open.anchor, wrapped)?
                }
                _ => return Err(Error::Correlation),
            }
        };
        Ok(Self {
            binding,
            mission,
            sink,
            history,
            projection_stamp: None,
        })
    }
    fn project(&mut self) -> Result<MissionProjection> {
        *self.sink.borrow_mut() = None;
        let view = self.mission.inspect();
        let result = self.sink.borrow_mut().take();
        let view = view?;
        let p = result.ok_or(Error::Unauthorized)?;
        if p.revision != view.revision
            || p.phase != view.phase
            || self.history != (view.phase == Phase::RecoveryOnly)
        {
            return Err(Error::Correlation);
        }
        let next = ProjectionStamp::from_projection(&p)?;
        if let Some(previous) = &self.projection_stamp {
            previous.check(&next)?;
        }
        self.projection_stamp = Some(next);
        Ok(p)
    }
}

#[derive(Clone, PartialEq, Eq)]
enum AliasIdentity {
    Catalogue(Box<Catalogue>),
    Principal(String, Location, Option<ProviderIdentity>),
    Profile(Target),
    Mission(Scope, String),
    Task(Scope, String),
}
impl AliasIdentity {
    fn conflicts(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Catalogue(_), Self::Catalogue(_)) => false,
            (Self::Principal(a, ..), Self::Principal(b, ..)) => a == b,
            (Self::Mission(a, attempt_a), Self::Mission(b, attempt_b)) => {
                a.owner == b.owner && a.mission == b.mission || attempt_a == attempt_b
            }
            _ => self == other,
        }
    }
}
struct Driver<A: Anchor, P: NativePolicy> {
    root: PathBuf,
    session: Session,
    initialized: bool,
    locked: bool,
    catalogue: Option<Catalogue>,
    active: Option<Active<A, P>>,
    hint: Option<(Option<String>, String)>,
    // Exact binding retained even when native create returns ambiguously.
    frozen: Option<MissionBinding>,
    pending: Option<PendingStart>,
    aliases: Aliases,
    attempts: BTreeSet<String>,
    missions: BTreeSet<String>,
}
// Retain the exact request commitment even when materialization failed
// before a full scope/spec could be frozen. Never keep raw prompt.
struct PendingStart {
    config: Configuration,
    catalogue: Catalogue,
    prompt_digest: c::Digest,
    prompt_bytes: u64,
}
impl<A: Anchor, P: NativePolicy> Driver<A, P> {
    fn remember_catalogue(&mut self, cat: &Catalogue) -> Result<()> {
        let mut next = self.aliases.borrow().clone();
        if !next.contains_key(&cat.handle)
            && next
                .values()
                .filter(|v| matches!(v, AliasIdentity::Catalogue(_)))
                .count()
                >= 128
        {
            return Err(Error::Limit);
        }
        let entries = std::iter::once((
            cat.handle.clone(),
            AliasIdentity::Catalogue(Box::new(cat.clone())),
        ))
        .chain(cat.principals.iter().map(|p| {
            (
                p.handle.clone(),
                AliasIdentity::Principal(p.registration.clone(), p.location, p.provider.clone()),
            )
        }))
        .chain(
            cat.profiles
                .iter()
                .map(|p| (p.handle.clone(), AliasIdentity::Profile(p.target.clone()))),
        );
        for (alias, identity) in entries {
            bind_alias(&mut next, &self.session, &alias, identity)?;
        }
        if next.len() > MAX_ALIASES {
            return Err(Error::Limit);
        }
        *self.aliases.borrow_mut() = next;
        Ok(())
    }
    fn may_configure(&mut self) -> Result<()> {
        if !self.initialized || self.locked {
            return Err(Error::RecoveryOnly);
        }
        if let Some(active) = &mut self.active {
            let projection = match active.project() {
                Ok(p) => p,
                Err(e) => {
                    self.locked = true;
                    return Err(e);
                }
            };
            if active.history || !projection.start_allowed {
                return Err(Error::Busy);
            }
        }
        Ok(())
    }
    fn history(&mut self, binding: MissionBinding, open: Open<A, P>) -> Result<ReplyBody> {
        binding.validate(&self.session)?;
        if self
            .frozen
            .as_ref()
            .is_some_and(|original| original != &binding)
        {
            return Err(Error::Correlation);
        }
        if let Some(pending) = &self.pending {
            let prompt = &binding.spec.principal_context[0].0;
            if pending.config != binding.config
                || pending.catalogue != binding.catalogue
                || prompt.content != pending.prompt_digest
                || prompt.bytes != pending.prompt_bytes
            {
                return Err(Error::Correlation);
            }
        }
        if let Some((mission, attempt)) = &self.hint {
            if attempt != &binding.attempt || mission.as_ref().is_some_and(|m| m != &binding.handle)
            {
                return Err(Error::Correlation);
            }
        }
        self.remember_catalogue(&binding.catalogue)?;
        bind_alias(
            &mut self.aliases.borrow_mut(),
            &self.session,
            &binding.handle,
            AliasIdentity::Mission(binding.spec.scope.clone(), binding.attempt.clone()),
        )?;
        self.active = None; // release OS handle only; independent anchor still owns custody
        self.hint = Some((Some(binding.handle.clone()), binding.attempt.clone()));
        self.frozen = Some(binding.clone());
        self.attempts.insert(binding.attempt.clone());
        self.missions.insert(binding.handle.clone());
        self.active = Some(Active::open(
            &self.root,
            binding,
            open,
            true,
            self.aliases.clone(),
        )?);
        self.initialized = true;
        self.locked = true;
        Ok(ReplyBody::Mission {
            mission: self.active.as_mut().ok_or(Error::Persistence)?.project()?,
        })
    }
    fn command<G: SessionGate<A, P>>(&mut self, gate: &mut G, req: &Request) -> Result<ReplyBody> {
        match &req.command {
            Command::Bootstrap => {
                if self.initialized || self.locked {
                    return Err(Error::Conflict);
                }
                self.locked = true;
                match gate.bootstrap(&self.session)? {
                    Bootstrap::Idle => {
                        self.initialized = true;
                        self.locked = false;
                        Ok(ReplyBody::Idle)
                    }
                    Bootstrap::History { binding, open } => self.history(binding, open),
                }
            }
            Command::Catalogue {
                mode,
                network_consent,
            } => {
                self.catalogue = None;
                self.may_configure()?;
                if *network_consent != (*mode == Mode::Network) {
                    return Err(Error::Unauthorized);
                }
                let cat = gate.catalogue(&self.session, *mode)?;
                cat.validate(*mode)?;
                if gate.now()? >= cat.expires_at {
                    return Err(Error::Stale);
                }
                self.remember_catalogue(&cat)?;
                let projection = cat.project();
                self.catalogue = Some(cat);
                Ok(ReplyBody::Catalogue {
                    catalogue: projection,
                })
            }
            Command::Start { config, prompt } => {
                self.may_configure()?;
                // A start command never silently resends previous context.
                if !text(prompt, 65536, false) {
                    return Err(Error::Invalid);
                }
                let cat = self.catalogue.take().ok_or(Error::Stale)?;
                let p = config.validate(&cat)?;
                if gate.now()? >= cat.expires_at {
                    return Err(Error::Stale);
                }
                if self.aliases.borrow().len() >= MAX_ALIASES {
                    return Err(Error::Limit);
                }
                if self.attempts.len() >= 256 || !self.attempts.insert(req.request.clone()) {
                    return Err(Error::Conflict);
                }
                self.locked = true;
                self.hint = Some((None, req.request.clone()));
                self.frozen = None;
                self.pending = Some(PendingStart {
                    config: config.clone(),
                    catalogue: cat.clone(),
                    prompt_digest: ai::content_digest(prompt.as_bytes()),
                    prompt_bytes: prompt.len() as u64,
                });
                let material = gate.prepare_start(
                    &self.session,
                    &req.request,
                    config,
                    &cat,
                    prompt,
                    self.active.as_ref().map(|a| &a.binding),
                )?;
                self.session.bind(&material.scope)?;
                ai::PayloadFormat::TextPlain.verify_bytes(&material.prompt, prompt.as_bytes())?;
                let spec = MissionSpec {
                    scope: material.scope,
                    principal: PrincipalSelection {
                        registration: p.registration.clone(),
                        location: p.location,
                        protocol: config.selection.protocol,
                    },
                    allow_network: config.permissions.network,
                    allow_delegation: config.permissions.delegation,
                    allow_async: config.permissions.async_tasks,
                    allow_mailbox: config.permissions.mailbox,
                    allow_result_inputs: config.permissions.result_inputs,
                    preferences: config.preferences.clone(),
                    allowed_profiles: config.profile_ids(&cat),
                    allowed_selectors: material.allowed_selectors,
                    network_filter: material.network_filter,
                    local_choices: config.local_choices(&cat),
                    resources: material.resources,
                    principal_context: vec![CoreFrame(material.prompt)],
                    allowed_inputs: vec![],
                    deadline_ms: material.deadline_ms,
                };
                let binding = MissionBinding {
                    session: self.session.clone(),
                    handle: material.handle,
                    attempt: req.request.clone(),
                    config: config.clone(),
                    catalogue: cat,
                    spec,
                };
                binding.validate(&self.session)?;
                if self.missions.contains(&binding.handle) {
                    return Err(Error::Conflict);
                }
                bind_alias(
                    &mut self.aliases.borrow_mut(),
                    &self.session,
                    &binding.handle,
                    AliasIdentity::Mission(binding.spec.scope.clone(), binding.attempt.clone()),
                )?;
                self.missions.insert(binding.handle.clone());
                self.hint = Some((Some(binding.handle.clone()), binding.attempt.clone()));
                self.frozen = Some(binding.clone());
                let open = gate.bind_start(&binding)?;
                self.active = Some(Active::open(
                    &self.root,
                    binding,
                    open,
                    false,
                    self.aliases.clone(),
                )?);
                let mission = self.active.as_mut().ok_or(Error::Persistence)?.project()?;
                self.locked = false;
                Ok(ReplyBody::Mission { mission })
            }
            Command::Inspect { mission, attempt } | Command::Cancel { mission, attempt } => {
                if self.locked {
                    return Err(Error::RecoveryOnly);
                }
                let active = self.active.as_mut().ok_or(Error::Unauthorized)?;
                if !active.binding.matches(mission, attempt) {
                    return Err(Error::Correlation);
                }
                gate.authorize_mission(&active.binding, &req.command)?;
                if matches!(req.command, Command::Cancel { .. }) {
                    active.mission.cancel()?;
                }
                Ok(ReplyBody::Mission {
                    mission: active.project()?,
                })
            }
            Command::Restore { mission, attempt } => {
                if !self.locked {
                    return Err(Error::Conflict);
                }
                if let Some((known, original)) = &self.hint {
                    if attempt.as_ref().is_some_and(|a| a != original)
                        || known
                            .as_ref()
                            .is_some_and(|m| mission.as_ref().is_some_and(|v| v != m))
                    {
                        return Err(Error::Correlation);
                    }
                }
                let (binding, open) =
                    gate.restore(&self.session, mission.as_deref(), attempt.as_deref())?;
                if mission.as_ref().is_some_and(|m| m != &binding.handle)
                    || attempt.as_ref().is_some_and(|a| a != &binding.attempt)
                {
                    return Err(Error::Correlation);
                }
                self.history(binding, open)
            }
        }
    }
}

/// Native composition root. No HostPort installation or JS bridge. Native
/// scheduler calls explicit actual NativeMission methods; no UI decision
/// logic or automatic driving. Privileged operations remain under the
/// actual NativeHost authority/anchor.
pub struct NativeUi<A: Anchor, P: NativePolicy, G: SessionGate<A, P>> {
    gate: G,
    driver: Driver<A, P>,
    nonces: BTreeSet<String>,
    in_flight: bool,
}
impl<A: Anchor, P: NativePolicy, G: SessionGate<A, P>> NativeUi<A, P, G> {
    pub fn new(root: PathBuf, session: Session, gate: G) -> Result<Self> {
        session.validate()?;
        Ok(Self {
            gate,
            driver: Driver {
                root,
                session,
                initialized: false,
                locked: false,
                catalogue: None,
                active: None,
                hint: None,
                frozen: None,
                pending: None,
                aliases: Rc::new(RefCell::new(BTreeMap::new())),
                attempts: BTreeSet::new(),
                missions: BTreeSet::new(),
            },
            nonces: BTreeSet::new(),
            in_flight: false,
        })
    }
    pub fn exchange(&mut self, req: Request) -> Reply {
        let body = match self.exchange_inner(&req) {
            Ok(body) => body,
            Err(e) => ReplyBody::Error {
                code: error_code(e),
            },
        };
        // Do not echo a foreign or malformed session as an authenticated
        // session. Callers must correlate the exact returned header.
        Reply {
            version: PORT_VERSION,
            session: if req.session == self.driver.session.alias {
                req.session
            } else {
                String::new()
            },
            request: if token(&req.request) {
                req.request
            } else {
                String::new()
            },
            body,
        }
    }
    fn exchange_inner(&mut self, req: &Request) -> Result<ReplyBody> {
        if req.version != PORT_VERSION
            || req.session != self.driver.session.alias
            || !token(&req.request)
        {
            return Err(Error::Correlation);
        }
        if self.nonces.len() >= MAX_NONCES {
            return Err(Error::Limit);
        }
        if !self.nonces.insert(req.request.clone()) {
            return Err(Error::Conflict);
        }
        let malformed = match &req.command {
            Command::Inspect { mission, attempt } | Command::Cancel { mission, attempt } => {
                !handle(mission) || !token(attempt)
            }
            Command::Restore { mission, attempt } => {
                mission.as_ref().is_some_and(|v| !handle(v))
                    || attempt.as_ref().is_some_and(|v| !token(v))
            }
            _ => false,
        };
        if malformed {
            return Err(Error::Invalid);
        }
        if self.in_flight {
            // Unwind after a possible gate/effect is not proof of absence.
            self.driver.locked = true;
            self.driver.catalogue = None;
            if !matches!(req.command, Command::Restore { .. }) {
                return Err(Error::Uncertain);
            }
        }
        self.in_flight = true;
        let driver = &mut self.driver;
        let session = driver.session.clone();
        let mut out = None;
        let result = self.gate.with_request(&session, req, |gate| {
            let r = driver.command(gate, req);
            let status = r.as_ref().map(|_| ()).map_err(|e| *e);
            out = Some(r);
            status
        });
        let inner_busy = out.as_ref().is_some_and(|r| matches!(r, Err(Error::Busy)));
        let result = result.and_then(|_| out.ok_or(Error::Unauthorized)?);
        if result.is_err() {
            driver.catalogue = None;
            // On any ambiguous effect-bearing or inspect/restore error,
            // fail closed until explicit recovery; no cached disclosure.
            // A catalogue request after a mission may itself revalidate
            // disclosure. Denial there must also permit explicit recovery,
            // not leave an unlocked driver behind an uncertain client.
            // A genuinely busy mission is not a failed disclosure.
            if !matches!(req.command, Command::Catalogue { .. })
                || (driver.active.is_some() && !(inner_busy && matches!(result, Err(Error::Busy))))
            {
                driver.locked = true;
            }
        }
        self.in_flight = false;
        result
    }
    fn live(&mut self) -> Result<&mut Active<A, P>> {
        if self.driver.locked || self.in_flight {
            return Err(Error::RecoveryOnly);
        }
        let a = self.driver.active.as_mut().ok_or(Error::Unauthorized)?;
        if a.history {
            return Err(Error::RecoveryOnly);
        }
        Ok(a)
    }
    pub fn advance(&mut self) -> Result<EffectKey> {
        self.live()?.mission.advance()
    }
    pub fn ready(&mut self) -> Result<Vec<EffectKey>> {
        self.live()?.mission.ready()
    }
    pub fn dispatch(&mut self, key: &EffectKey) -> Result<EffectState> {
        let a = self.live()?;
        if key.scope != a.binding.spec.scope {
            return Err(Error::Correlation);
        }
        a.mission.dispatch(key)
    }
    pub fn receive(&mut self, key: &EffectKey, outcome: &Outcome) -> Result<EffectState> {
        let a = self.live()?;
        if key.scope != a.binding.spec.scope {
            return Err(Error::Correlation);
        }
        a.mission.receive(key, outcome)
    }
    pub fn tick(&mut self) -> Result<()> {
        self.live()?.mission.tick()
    }
}
