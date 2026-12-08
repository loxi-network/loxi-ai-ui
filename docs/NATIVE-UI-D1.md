# LOXI-40 D1 — privileged native UI composition

## Scope and immutable references

D1 composes the existing UI presentation contract with the **actual**
`loxi-ai-native-host::NativeMission` and its single pinned Engine. The
native adapter is a Unix-only Rust library, not a new server, IPC protocol,
browser extension, application shell, second state machine or production
authority. The existing portable `UiCoordinator` remains available to its
original callers; NativeUi does not instantiate it or a second Engine.
It reuses its approved private projection function and the same public
mission projection.

| Reference | Commit | Tree |
|---|---|---|
| UI base | 31d39a87c3b9791c64304c93d671f6fd3777a1ed | 62e7b713579aeed584e8dce43d7e15e8df86e2ce |
| Coordinator + AI contracts + B1 native host (one normal Git source) | 78474cff0be33169c3d26cc65ca70f137dca454a | a9e3077117c3ed3aa55e27e0b2013775771747a2 |
| Previous portable Coordinator reference | 398aa9980e9279ef1d8cb963e4d1a2d4223e4c80 | 06d33d51473f81bd5608ccbdb7f4726c93fc9c00 |
| Core (exact transitive pin) | 9313bd761f96da1b609326ef77dedbc1bc24bbb5 | b1aa5a834e1fd338fe98ddc09c1f5070f3785fd0 |
| B2 Worker (integration reference only, not a dependency) | 2aebb066885791589d5ec049b90fd3f3079e767a | 13d71b0468f29a3e8cd6fcbe7077bc760b5858db |

The exact B1 object exists locally; the root Cargo manifests, contract
source and coordinator/ tree compare byte-identically to the previous
portable reference (sessions 46597, 75764, 16605). The local Coordinator
main is divergent fc42b7d361fc8760b09d37ac99ad57a3a2f94be8,
tree 0158fd3f086e22c0b04e09ad4d74ea64bbcbfd47; it is not the dependency
or the approved B1. No changes were made to that repository. The adapter
pin and TypeScript's revision constant move together to the exact B1
commit so that the actual NativeMission and portable adapter share the
same Rust types (including one AI contracts package and one Core).
Only the native target adds the host dependency. The Rust lock update
changes those source revisions and adds the native host dependency;
registry versions are unchanged. Root npm manifests/lock, UI behavior,
portable projection and prior tests remain unchanged.

## Native request and custody boundary

`native::NativeUi<A,P,G>` accepts the existing command semantics as typed
in-process requests, with opaque session/request aliases and version.
It has no browser decoder or caller-selectable private storage paths,
scopes, registrations, credentials or payload refs. The trusted native
composition supplies the root, authenticated owner and canonical session
identity, independent `Anchor`, `NativePolicy` and `SessionGate`. No
default granting implementation is supplied. The native interface is
privileged Rust code, not an authentication protocol.

* SessionGate must authenticate current request origin, user/owner, session,
  gesture, consent and revocation, serialize concurrent clients and
  independently and durably bind nonces, alias namespaces, attempts and
  mission custody. A positive Bootstrap::Idle is an assertion from that
  authenticated authority, never inferred from an absent local file/row.
  Otherwise bootstrap uses exact historical custody, or fails closed.
* Catalogue is explicit, local/no-egress by default. Network mode requires
  explicit network consent. The private catalogue binds opaque aliases to
  exact registrations, supported protocols, location and exact profile
  descriptors/targets. Expiry, conflicts, aliases, selection and
  permission compatibility are checked, with no ranking or enrollment.
  Price remains null. The authority must observe actual availability.
* Start freezes the selected registration/protocol/mode, exact catalogue,
  permissions and optional restrictions. No UI decision tools or automatic
  profile selection exist. R2 preflights the exact permitted local choices
  against the pinned MissionSpec maximum of 32 before any attempt reservation,
  prompt materialization, binding or anchor acquisition. The catalogue still
  supports 64 entries; remote entries do not count toward that local maximum.
  No automatic truncation, ranking or compulsory agent selection. The UI
  checks the same bound in the configuration step and explains the explicit
  choices: optional restrictions (including an empty list) or no delegation.
  Known deterministic catalogue, selection, permissions, prompt, expiry,
  attempt and alias capacity checks precede prepare_start; private
  material supplied only by the trusted gate is not presumed known before
  that call. SessionGate::prepare_start must positively
  reserve the attempt and verify durable session admission *before*
  materializing the explicit prompt. The adapter verifies the actual
  TextPlain ref against the prompt bytes, binds the exact owner/session
  and constructs the actual MissionSpec, including resources/deadlines,
  local choices and ANDed profile/selector restrictions. The privileged
  gate supplies additional restrictions, never a caller-controlled
  grant. The only principal context is this explicit prompt; allowed_inputs
  starts empty. No prior message is silently resent. A private digest
  commitment and, once available, the exact frozen binding are retained
  through failure; raw prompt text is not retained as UI history.
* bind_start must durably bind the original spec, attempt and alias to
  authenticated custody before furnishing the actual host policy/anchor.
  A remote Principal additionally requires the exact B1 Registration
  (including provider model and endpoint binding) and ProviderGate;
  missing/mismatched binding does not fall back to another executor.
  Local mode never uses that remote path. NativeMission::create or
  create_with_principal_provider opens the real host's independent
  anchor-backed single-writer filesystem journal and constructs Engine.
* Inspect and cancel authenticate the exact live mission/attempt. Cancellation
  calls NativeMission::cancel with separate live control authority; it is
  not a stop proof. A privileged native driver may explicitly call
  advance/ready/dispatch/receive/tick on the same NativeMission; no UI
  retry, automatic loop, scheduling, or direct Host/Engine bypass. All
  actual effects remain under NativeHost's live authority and anchor,
  with exact task-target restrictions checked before entering the effect
  gate. Stop/control effects are dispatched explicitly by that driver.
* Restore uses only the original durable mapping and NativeMission::restore;
  it does not create on missing history or assume that dropping a Rust
  object, OS lock or timeout releases physical custody. The independent
  authority must authorize historical fencing. RecoveryOnly never permits
  execution or new admission. Unresolved/unknown effects and tasks clamp
  startAllowed false. Even a positively settled view is not sufficient:
  the session authority must independently prove new admission.
* Local in-memory correlation bounds (4096 nonces/aliases, 128 catalogue
  bindings, 256 attempts) do not replace durable session authority.
  Catalogue, Principal, profile, mission and task alias namespaces are
  checked for reuse/rebinding, including across missions of the same
  native instance. Errors or ambiguous start/inspect/control/restore
  results lock the instance until explicit historical recovery; no
  silent second start or re-execution. The gate must preserve original
  reservations and aliases across process restart, denial, lost replies
  and concurrent instances.

## Committed provenance and live disclosure

NativeMission exposes a MissionView with OutputView metadata (ID, media
type and byte count), but not the original full PayloadRef. D1 composes a
private wrapper of its existing mandatory Authority. This is not a
journal writer: it intercepts only the exact pinned snapshot bytes passed
by the actual Engine to the existing NativeHost persist callback, reads a
bounded subset of its immutable schema and delegates the original
callback to the actual host. No caller provides a snapshot or revision,
and no separate FS read/path lookup is used by production projection.
It clears cached snapshot and pending display before every persist
attempt; stores the parsed snapshot only if the original durable CAS,
publication/readback callback and outer policy all succeeded. Missing
callback, swallowed error, failed/ambiguous commit cannot become a
current snapshot. NativeHost additionally authenticates the current
anchor commitment and exact disk bytes under its guard.

Inside NativeHost's authorize_view guard, after the independent native
view authorization, the wrapper checks the exact immutable MissionSpec,
revision, phase, answer, ordered tasks and original effect sequences,
states, observations and call identities against the actual MissionView.
For a successful task it uses the original committed LocalStopped
report/original invocation (or authenticated NetworkAck report,
hold/ack/receipt where applicable), binds the full report to its actual
original request/descriptor/parameters and checks status and exact
OutputView correspondence. Network result handling is defensive
projection over the pinned contract, not implementation of Grid.
Actual independent verification of stop, disposition, source and
permission remains mandatory in NativePolicy/Authority.

The separate current NativePolicy::authorize_presentation sees the
private exact binding/view/original task records inside the native anchor
guard. It authenticates original alias mappings, objective/labels,
typed failures, final answer, actual storage reference and disclosure
authorization. Preconstructed AuthorizedText is forbidden here. Each
disclosed result must instead carry the original task ID and complete
PayloadRef and actual bytes. D1 requires exact equality to that original
report output, verifies the digest/schema/size against the bytes,
rejects duplicates and foreign tasks, and only then creates the existing
AuthorizedText projection. Initially withheld output is null; it is not
fabricated or fetched by public metadata. R2 preserves the existing
same-Engine-revision exact projection contract: after successful native
inspection, the active instance retains only a private digest of the
projection and revision plus the opaque aliases of disclosed task results
and objectives, not cached result text. Every view is newly authorized
and materialized inside the native guard. An identical freshly authorized
projection is valid at the same revision. Any changed projection at that
revision (including withholding after prior disclosure, newly revealing
previously withheld data, or changed admission) fails with the existing
unauthorized error. Removing previously disclosed task result/objective
also fails if genuine Engine progress occurred. The digest is not a
revision, authorization or durable authority and is never published.
No synthetic revision, redaction-as-progress, or cached-result fallback.
Projection uses the existing checks for
bounded plain text, status and MIME. It emits only opaque handles,
authorized text/labels and typed states/errors, not private IDs, digests,
full refs, credentials, endpoint binding, raw journal or receipts.

The detached reply is returned only if NativeMission::inspect and its
outer anchor check completed successfully and the request gate itself
completed successfully. A failed gate after its callback does not yield
the captured projection. No cached public view is reused after denial.
The existing client same-revision conflict check is unchanged. The typed
denial clears the visible mission, private results and configuration and
locks normal execution until explicit authenticated historical restore.
An attempted reconfiguration can itself revalidate the prior mission:
a failed live catalogue request clears its visible mission as well, and
native failure locks recovery (an actual busy rejection is not a new
admission or a disclosure failure). Restore may freshly authorize an
initially withheld historical projection at the actual durable
RecoveryOnly revision; it never resumes execution, proves release or
replays an effect.
Real external reply serialization/egress must still be protected by a
transport-specific live authorization boundary; there is no such
transport in D1.

## Browser and remaining integration decisions

The root page continues to pass host=null. The single-step permissions
modal and chat flow remain; R2 adds only the explicit preflight explanation
and confirmation guard for over-limit local choices and fail-closed live
catalogue error handling. The same-revision client consistency check is
unchanged. No global/postMessage bridge, fake browser
CAS, listener, HTTP/WebSocket server, funnel, extension or JS mock is
introduced. The typed native API is not an installed HostPort. The
installed Google Chrome/Safari, WebKit framework, Xcode/Swift tooling and
cargo-tauri binary were observed read-only (session 77905). They do not
provide an authenticated binding from the existing browser to this Rust
library. A native WebKit container is a possible *future* packaging
decision, but would require an explicitly selected application shell,
trusted code origin/navigation and per-request/egress authorization,
native Rust linking/IPC and durable owner/session custody. No cached
Tauri/Wry/WebKit Rust crates were observed in the isolated approved
dependency cache; the CLI alone cannot create the required trusted
composition. No new install, native app build, dependency download,
insecure IPC, or browser capability is assumed.

D1 does not provide an actual independent durable session/mission
anchor, OS/owner authentication, live consent or data/alias authority,
physical execution/stop/custody/release, credential/endpoint registration,
real B1 HTTP/Pending transport, B2 launcher integration, Grid/WebLLM,
or browser transport. These are explicit integration gates, not a
working app. Historical multi-turn context is not implemented: a durable
authorized conversation reference and proven settled prior mission
would be required before allowing prior context. No additional user
history is collected or transmitted by D1. A later decision on packaging
and transport plus actual authorities is necessary for an operational UI.

## Offline validation

The versioned native integration tests use the actual exact pinned
NativeMission, NativeHost, Engine and real private filesystem CAS,
atomic publication/readback and restore. Session, independent anchor,
authorization, terminal evidence and actual effects are **synthetic
fixtures only**, not production implementations. Their explicit virgin
flags, reservation state and history fencing simulate positive
authority; they never make production claims from filesystem absence.
The B1 remote-Principal tests exercise its real request/response codec
using a bounded synthetic response, never real HTTP or inference.
Tests cover both Principal protocols; local-only/explicit network
consent; exact session, scope, selection, catalogue and attempt;
duplicate/conflicting aliases and nonce; committed full-ref substitution
with the same public ID/MIME/length, corrupt bytes, withheld and denied
disclosure, denial after callback; absent/missing/corrupt/rolled-back
snapshot; failed/omitted/ambiguous persistence, no replay, explicit
control, recovery-only history and unresolved cancellation. The
existing portable tests are retained.

Local-object-only cache seeding: isolated .local/cargo-home-d1 copied
from existing approved cache and exact B1 object imported from the
sibling local Git object (75764 exit 0); no shared cache mutation or
network. Normal lock generation and initial check 27735 exit 0.
The test target .local/target-d1-final was initially absent (12574);
no isolated copy shares this target. One build lane, Rust/Cargo 1.88.
Use the existing toolchain, no package install:

```sh
export CARGO_HOME="$PWD/.local/cargo-home-d1" CARGO_NET_OFFLINE=true
export CARGO_TARGET_DIR="$PWD/.local/target-d1-final" CARGO_BUILD_JOBS=1
cargo fmt --check --manifest-path adapter/Cargo.toml
cargo check --offline --locked --manifest-path adapter/Cargo.toml
cargo test --offline --locked --manifest-path adapter/Cargo.toml --test native_composition -- --test-threads=1
cargo test --offline --locked --manifest-path adapter/Cargo.toml -- --test-threads=1
cargo check --offline --locked --target wasm32-unknown-unknown --manifest-path adapter/Cargo.toml
node ../../../../../node_modules/typescript/bin/tsc --noEmit --pretty false
node --test --test-concurrency=1 tests/*.test.ts tests/*.test.mjs
```

The first native run 12574 exit 101 (6/8) exposed a test mistake:
asynchronous StartTask resolves its original effect on Running, so
the synchronous terminal test must use SpawnAgent. The fixture was
corrected (29183 exit 0, 8/8). Expanded tests include B1 remote selection
and valid old revision rollback (36883 exit 0, 10/10). Next production
build is deliberately not attempted: @next/swc-darwin-arm64 binary is
absent, as previously established and reconfirmed in 77905.

Final session 4754 exit 0: fmt/check, native focal 10/10, full Rust
12/12 (10 native + 2 original portable), wasm32-unknown-unknown
check, TypeScript noEmit and Node 26/26 (including actual React/jsdom
UI tests). Test executable paths/names were verified in the exclusive
target; no copied reviewer binary, Next build, network or inference.

### R2 independent review regressions

Original reviewer test file SHA256
52d81458fe87700ce8ad72d7e63f8c294f9ed02a6df99ee355c20358c96b1fe7
was copied without changes to
.local/impl-worker19-d1-r2.u50rWS/adapter/tests/native_composition.rs.
Its initially absent exclusive target was .local/impl-worker19-d1-r2.u50rWS/target.
Baseline 67825 exit 101, 2 FAIL / 1 PASS: 33 local choices consumed
one prepare, reservation, binding and anchor before Engine rejected;
same Engine revision 8 changed a disclosed result to null. The
post-callback denial probe already passed. All three original assertions
are unchanged and pass after the fix (19929 and final 58829 exit 0);
original and copied test hashes remain identical. No test expects an
invented projection revision or modified successful response contract.

Versioned native R2 tests cover 32/33/64 local choices with catalogue
retention and zero prepare/reservation/binding/anchor/filesystem effects
on overflow; mixed catalogue, exact optional restrictions and disabled
delegation; identical freshly authorized projections, initially withheld
results, same-revision disclosure narrowing/widening, actual higher
Engine revision with revoked disclosure, post-callback denial and
settled reconfiguration denial, unchanged disk snapshot on denial,
historical recovery at the actual committed revision, no replay.
Client and React DOM regressions cover preflight before host start,
no mandatory secondary selection, no same-revision conflict relaxation,
typed denial clearing private results, and explicit recovery only.

Candidate target .local/target-d1-r2 was initially absent and is
exclusive to the versioned candidate (96799 exit 0, first four R2
native regressions). 14360 exit 0: tsc and Node 30/30. Final session
12957 exit 0: fmt/check, native focal 15/15 (10 R1 + 5 R2), full Rust
17/17 (15 native + 2 portable), WASM check, tsc noEmit and Node
30/30 (27 client + 3 actual React DOM). Existing private cargo-home-d1,
one heavy lane, locked offline, no shared cache changes. Existing
browser, production authorities, runtime/stop/release, B1 HTTP/Pending
and packaging/transport gates remain unchanged.
