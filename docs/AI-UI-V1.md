# AI UI V1 — LOXI-39

This describes the original approved portable UI. For LOXI-40 D1's
later exact B1 dependency, native composition and still-blocked browser
HostPort, see [NATIVE-UI-D1.md](NATIVE-UI-D1.md). The original portable
behavior and historical evidence below are preserved.

## Scope and exact references

This is the presentation/consent migration, not a new inference service.
The user chooses a Principal; only that Principal decides discovery,
decomposition, exact secondary profiles, delegation, evaluation, retries
and final synthesis. The UI does not parse or emit tool decisions,
rank profiles, choose a model, run a delegate, change provider or protocol,
or infer availability or success from missing records.

| Approved reference | Commit | Tree |
|---|---|---|
| UI base | 0bf0733cb2b545aca86bbc5e22ad3077ea188fb0 | 8b7d6ff1cb90d245718df63207812f54ce74f544 |
| Coordinator and AI contracts (normal Git dependency of adapter) | 398aa9980e9279ef1d8cb963e4d1a2d4223e4c80 | 06d33d51473f81bd5608ccbdb7f4726c93fc9c00 |
| Original AI contracts base (reference; same approved contract bytes) | acf91c612b6b4ba071bfb318111ee86d5c82497e | a65ed872f163ab9b85f9b918c6aa59c2200f3165 |
| Core (transitive exact pin) | 9313bd761f96da1b609326ef77dedbc1bc24bbb5 | b1aa5a834e1fd338fe98ddc09c1f5070f3785fd0 |
| AI Architect (integration reference) | 6c23efeed9c08899cfd94a0d1b5b4c17653212fd | ad5592871f7898bc14a45c46716c38f7d5ab63e6 |
| AI Worker (integration reference) | e982bc4323d0636c6f3e2d4b6b5008d2ff3f7748 | 459d203b413dc16b82239a641549ccaf4de55b5c |

Exact local Git objects inspected; adapter Cargo.lock uses the normal Git
revision of Coordinator (and its own existing AI contracts package), and its
transitive Core revision. No copied canonical AI/Core wire definitions or
modified approved repositories. AI Architect/Worker, Grid and SDK transports
are not UI dependencies.

Read-only inventory: historical sdk/ai-ui/app/page.tsx,
mission-client.ts, sdk/ai/orchestration/ui-mission.mjs; approved
AI-COORDINATOR-V1, AI-CONTRACTS-V1, AI-ARCHITECT-V1, AI-WORKER-V1 and
their APIs. The old UI combined model and mode selection, preferences,
optional secondary restrictions, remote/local consent and a task trace.
This implementation keeps that chat + activity experience and familiar
Spanish terminology, consolidating consent into one modal. It does not
port legacy local endpoint/funnel, browser credential/JWT storage,
public-session enrollment, postMessage transport, local JavaScript
Principal loop, SSE protocol-change events, billing, dashboard,
provider URLs, sharing, runtime load/download, or payment panels.
Those are not required to select and operate the V1 mission.

## UI and consent

Next 15.5.26, React/ReactDOM 19.3.0 and TypeScript 5.9.3 use the
already installed root toolchain. Static export is the intended UI
artifact; no backend/API routes, external fonts/assets, inference
server, network tunnel or embedded runtime. No local server was started.
The optional development script is solely a Next presentation tool.
The default page passes host=null and displays the host-unavailable
state: no production fixtures, hardcoded model rows, fallback, mock
network or generated answer. The reusable LoxiApp accepts an explicitly
installed trusted HostPort at the composition root.

One accessible dialog contains:

- Local private (default) or explicitly authorized network mode.
  Mode change invalidates prior selection/catalogue. Local catalogue
  consultation can only use locally authorized custody; network
  catalogue requires explicit network consent before requesting it.
  No automatic network discovery, model registration or publishing.
- Exact Principal chosen from the host's authorized UI aliases; no
  default selection. A currently informed available registration is
  required, but availability is only a projection, never a permit.
  Native tools is default; JSON requires a deliberate choice and
  explicit support. Unsupported native tools does not switch to JSON.
- Natural language preferences (2000 UTF-16 units), not policy.
  Delegation is offered by default but not active without confirmation.
  Local Principal can use consented local delegates; remote Principal
  needs separate opt-in to local tasks and return of their results.
  Network consent warns about data egress and participant visibility.
- Optional manual profile restriction, exact authorized opaque aliases.
  Null means unrestricted *within existing consent/host authority*;
  an empty list permits no secondary profiles. No mandatory secondary
  selection. Additional async, mailbox and prior-result-input permissions
  are optional and disabled by default; mailbox needs async. Direct-only
  mode disables all secondary permissions.
- Explicit final confirmation of the whole selection/permissions.
  Reconfiguration clears or revalidates the draft; never changes the
  immutable configuration of an in-flight mission. A later start is a
  separate user gesture and requires current catalogue and host custody.

The composer submits one explicit prompt (bounded 65536 UTF-16 units)
with frozen selection and preferences. Prior transcript is not implicitly
sent; UI is not a durable conversation store. Configuration/visible
mission are in memory only; no localStorage/sessionStorage/credential
cache. Session replacement remounts the chat. The activity panel renders
only the authorized chosen profile label, locality, objective if
disclosed, typed state/error and authorized text result if available.
Results are plain escaped React text, not HTML, arbitrary links or
raw logs. Null text means not disclosed/available; no synthetic result.
Price is null/unknown: approved AI catalogue does not provide a price
contract, and free-only execution policy is not a price observation.
No worker count, topology, private registration IDs, raw profile/task
IDs, credentials, leases, storage refs, provider URL or raw journal in
the browser projection. Host mints opaque ui_ aliases scoped to the
authenticated session/mission/catalogue and maps them privately.

## Explicit host boundary (LOXI-40)

app/host-contract.ts is a proposed in-process UI **port** and a bounded
presentation schema, not an existing HTTP/WebSocket API, new canonical
wire protocol or authentication mechanism. HostPort has a version,
approved Coordinator revision, authenticated session alias and exchange
method. It is installed by trusted composition, not fetched from a URL,
global variable, browser message, fixture, storage or caller-supplied
configuration. Actual LOXI40 host is absent. The port describes what that
integration must implement, not authority implied by a type or alias.

| Command | Required host behavior |
|---|---|
| bootstrap | Local/no-egress custody inspection on mount. Return idle only on positive authenticated durable evidence that a new start is permitted (not a missing record). Otherwise use Engine::restore for an exact historical scope or return typed unavailable/uncertain. No execution. |
| catalogue | Explicit requested scope, no prompt/preferences. Local only or network after separate consent. Resolve actual authorized Principal registrations and exact profile projections via existing authority/catalogue, with TTL, supported protocols and availability from observed evidence. No ranking, enrollment or default registration. |
| start | Exact session/request identity, catalogue, selected Principal and frozen permissions + explicit prompt. Authenticate real user gesture/consent, resolve exact aliases, revalidate live registration/capability/deadline/privacy/billing-free policy, durably record immutable attempt before any external effect. Construct actual MissionSpec (scope, PrincipalSelection, ANDed allowlists, local choices, network filter, resources, deadline, authorized context and input references). The prompt must be materialized and authorized using real Core/AI refs. A UI checkbox, label, UUID, cached option or preference does not confer authority. Drive the approved Engine exclusively using actual Host methods. |
| inspect | Read the exact authorized live mission. Revalidate disclosure on the projected result before egress. No new semantic decision or retry. |
| cancel | Separate explicit current control authority; call Engine::cancel and only dispatch exact authorized control effects. Do not imply a positive stop from an accepted request. |
| restore | Authenticate original durable attempt/mission, never create if not found. Engine::restore is recovery-only, preserves historical evidence and uncertainty, never replays. If recovery cannot be authenticated return an error, not idle. |

Each request carries a fresh cryptographic browser nonce (attempt on start),
exact port version/session; response must echo it. Host must atomically
bind these correlation handles to authenticated owner/session and durable
scope/selection; nonce is not authentication. Host must serialize concurrent
mounts/tabs and establish single writer, anti-rollback and virgin-vs-missing
custody; browser memory is not a journal or global dedup. The host must
apply runtime and control deadlines and live gate checks at effect entry,
persist before external effects, and use actual authorized data,
transport and terminal/receipt evidence. No implicit local enrollment,
egress, untrusted code/provider, credentials or hidden retry. A genuinely
private host must ensure local-only persistence, context and execution,
including bootstrap/catalogue and errors; UI cannot enforce a malicious
host's physical behavior.

mission-client.ts accepts only closed object response shapes, exact
request/session/mission/attempt/selection, nonregressive revisions and
stable task identity/target, terminal and uncertain-state invariants.
It fails closed on unknown fields (including raw private fields),
invalid result/state combinations, protocol/mode changes, permissions
mismatch and inconsistent same-revision views. A single in-flight command
prevents local double sends; no automated retry, polling, fallback or
protocol/provider switch. Start/cancel/inspect errors conservatively lock
the session, clear visible private results and configuration, retain
minimal attempt/identity metadata and offer only explicit recovery.
An unresolved task/effect, active phase or recovery-only projection cannot
grant another start, even with a misleading host flag. Exact terminal task
state is preserved; cancel_requested, unknown and stopped_unresolved do
not establish logical completion. Recovery-only remains read-only, including
a remount. A separate authorized external reconciliation is required for
future safe custody. No inferred new admission from absence of record.

R2: the reply boundary captures one detached immutable plain-data tree
from own property descriptors before validation, and consumes only that
tree. No getters, post-validation structuredClone of the original, sparse
arrays, custom prototypes, hidden/symbol fields, cycles or exotic values.
Capture bounds: 4096 nodes, depth 12, 32 own fields per object, 128 dense
array entries, 2,000,000 cumulative UTF-16 units (keys and strings).
Reflection errors fail closed. In-process HostPort still requires trusted
code: JavaScript Proxy reflection traps may execute, and enumeration
itself is not a sandbox/resource-isolation mechanism. Their reported
values are captured once and the resulting tree, not the proxy, is
validated. UI state, accepted projections and configuration are frozen.
Mode and network consent must be literal enum/boolean before catalogue I/O.

The client freezes the authorized catalogue's profile-to-locality mapping
at start, rejects contradictions even in mixed or unrestricted scope,
and retains alias/locality continuity across accepted catalogues, tasks
and historical views (4096 aliases; no eviction). New profiles outside
the frozen catalogue can only enter via host-authorized network discovery
in unrestricted delegated network scope. Local choices are preauthorized
and frozen by the actual MissionSpec, not discovered mid-mission. A
previously accepted mission handle is bound one-to-one to its start
attempt throughout the client session (256 bindings, no eviction or reset
on reconfiguration); capacity exhaustion blocks new starts before I/O.
These are bounded client consistency checks, not durable global custody:
the host must enforce exact authenticated mappings and discovery evidence
across remounts, concurrent tabs and actual effects. RecoveryOnly permits
no open effects, and RecoveryOnly/Cancelled/Expired cannot contain
Queued, Running or CancelRequested tasks; the actual engine turns
unresolved work into Unknown, preserving terminal/StoppedUnresolved
evidence. Answered and Failed may legitimately retain pending work; such
states do not authorize a new start.

adapter/ is a real portable Rust library over the exact approved
loxi-ai-coordinator crate (not a duplicate state engine). UiCoordinator
owns Engine and delegates create/restore/advance/ready/dispatch/receive/
cancel/tick to the actual API. project calls Engine::inspect (including
Host::authorize_view) then requires a separate DisplayAuthority for exact
scope/registration/selection and task metadata. DisplayAuthority is a
privileged proposed host integration trait, not a production authorization
implementation. It binds opaque UI aliases to actual private identity,
exact task view and source metadata. The projected fields deliberately do
not serialize private Target, task ID, output ID, effect IDs, scope,
canonical catalogue frames or raw receipts. A materialized text result
must bind an exact OutputView with matching length and text/plain MIME
and success/partial state. The trusted host must independently verify the
actual canonical bytes/digest, exact task objective and typed failures
and authorize disclosure under a serialized current gate (including
actual egress). Missing materialization means null, not success. Result
references alone do not prove read authority. The adapter checks current
selection on create and requires authenticated original binding on
restore; it clamps startAllowed to positively terminal tasks and no
open/unknown effects, never recovery-only. Effect failures are actual
typed observations, not arbitrary provider error strings.

The browser port intentionally has no transport implementation or JS/WASM
binding for Host callbacks yet. LOXI40 must connect it to UiCoordinator
and real authenticated host/custody, including exact UI alias mapping
and fresh consent, live Principal provider, AI Architect catalogue/
prepare/submit/status/cancel/result with authorized Grid observation/
hold/receipt and data services, real durable CAS and independent
supervision, and current privacy/disclosure. The approved Grid gaps
identified in AI-COORDINATOR-V1/AI-WORKER-V1 remain. No API is invented to
close them. LOXI41 must implement WebLLM/extension integration,
immutable artifact identity, authorized browser transport/local runtime,
independent stop evidence and private durable custody. Neither ticket is
implemented here. Rust WASM target compatibility is not a browser host,
runtime or WASM deployment.

Historical multi-turn chat context is also pending LOXI40: this ticket
does not implement authenticated durable conversation continuity or silently
resend previous context. Each explicit prompt remains a separate mission.

## Offline evidence and reproduction

The existing ancestor node_modules resolves exact direct versions in
package.json (including test-only jsdom 26.1.0; Node 26.10.0). No npm
install, node_modules copy or shared dependency mutation. R2 adds a
standalone lockfile v3 derived strictly from the existing ancestor
package-lock.json (SHA-256
276f0a0991f4aaccae480520d1d876b7e9a91d4a9cc42f40ef14b8f96929cd5b).
The exact dependency/optional/peer closure uses the recorded resolution
paths, versions, registry URLs, integrity and platform metadata; local
npm 11.19.1 Arborist loadVirtual and calc-dep-flags recomputed standalone
flags and verified all edges before and after serializing the lock.
All 99 package entries preserve source version/resolved/integrity and
dependency/platform metadata; 129 resolved edges, seven absent optional
peers. The installed hidden lock was cross-checked (68 metadata entries,
31 absent optional/platform entries; optional package payloads may be
missing). Session 37849 exit 0, network denied and shared dependency
writes blocked, no reify/install or cache fetch. Source and hidden lock
hashes remained unchanged. New package-lock.json SHA-256
07349290366d8fe9ac03e54d8bb7e4abf37d5e329973663bffa17fc2fddb4a99.
This establishes the exact metadata graph, not a fresh-install test or
availability of every package payload/binary. Tests continue to use the
existing installed tree. With the currently approved worktree layout:

```sh
node ../../../../../node_modules/typescript/bin/tsc --noEmit --pretty false
node --test --test-concurrency=1 tests/*.test.ts tests/*.test.mjs
export CARGO_HOME="$PWD/.local/cargo-home" CARGO_NET_OFFLINE=true
export CARGO_TARGET_DIR="$PWD/.local/target" CARGO_BUILD_JOBS=1
cargo fmt --check --manifest-path adapter/Cargo.toml
cargo check --offline --locked --manifest-path adapter/Cargo.toml
cargo test --offline --locked --manifest-path adapter/Cargo.toml
cargo check --offline --locked --target wasm32-unknown-unknown --manifest-path adapter/Cargo.toml
```

Rust cache seeded in this candidate's ignored .local directory: exact
Coordinator commit imported from its sibling local Git object via
file-only Git fetch, exact existing Core cache copied, only required
registry index entries and .crate files copied from approved cache.
No shared cache modification or network fetch. Cargo.lock fixes the
Coordinator/AI/Core revisions and registry versions. Native integration
tests exercise the real Engine with a synthetic in-memory Host and
DisplayAuthority, both protocols, task lifecycle, authorization, typed
projection, exact bindings and recovery-only. TS client/DOM tests
exercise actual UI controls and validated projections with synthetic host
data only in tests. No real provider, transport, live authority, browser
WASM runtime, durable production storage, physical execution or stop
certification is claimed.

Next build attempted with existing binaries only, cpus=1, telemetry
disabled, npm offline and macOS sandbox denying all network access and
writes to shared node_modules/root npm manifests. Session 4996 exit 1:
the installed @next/swc-darwin-arm64 package directory contains only
package.json and README.md; native binary is absent. Next failed before
optimized production build. Session 88529 confirms the binary is absent.
No install/download/retry (including R2), no generated out/index.html, no static export
PASS. Typecheck and actual React/jsdom rendering/interaction tests are
separate from this blocked build. A real host mission is not testable
until LOXI40/41 gates are implemented; no inference or external services
were invoked.
