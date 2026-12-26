# Foundation specification

Build independently usable Rust libraries that compose into an agent application. Use flow-based programming (FBP) for work and data flows. Use ordinary library calls for storage, authorization, configuration, and other work that does not need a flow. Maintain one current API.

Read the [glossary](../GLOSSARY.md) for domain terms. The sections below specify required behavior, not implementation status.

## Library boundaries

| Library | Responsibility |
| --- | --- |
| `phenix-graph` | Author, compose, compile and execute bounded networks. |
| `phenix-plugin` | Register contributions and retain plugin revisions and code. |
| `phenix-kernel` | Build host-approved contributions into one running network and give it exclusive session access. |
| `phenix-schema` | Identify portable schemas shared by Graph and Storage. |
| `phenix-storage` | Authorize resource access, persist values, and publish invalidations. |

Graph, Plugin, Storage, and Schema work without Kernel. Graph has no dependency on Storage or Kernel. The agent application owns product policy. Graph accepts opaque capabilities; the resource library enforces their authority.

## Extension parity

- Preserve concrete types and static dispatch for typed construction and data access. Erase types at heterogeneous runtime extension boundaries; make runtime-selected behavioral contracts dyn-compatible. Use ordinary closures for single-operation contracts and avoid making the enforcing runtime generic over its plugins.
- Represent intentionally open domains with a common type or behavioral contract. Named constants, constructors, and standard implementations are ordinary members of that domain. Adding an implementation within the contract must not require changing its consumer.
- Defaults supply ordinary values; presets assemble ordinary configuration or contributions through public APIs. Make precedence, selection, and required capabilities explicit. Equivalent configuration must not behave differently because of its construction path or origin.
- Standard and external implementations use the same registration, resolution, validation, execution, and lifecycle contracts. Expose the operations needed to reproduce standard behavior. Keep authority, provenance, and code ownership explicit and independent of implementation origin.
- Use enums for intentionally closed alternatives, structural forms, protocol outcomes, and state machines. Keep mandatory invariants in the enforcing library. Do not introduce extension points for behavior that is intentionally closed. Internal specialization must preserve the contract and be justified by measurements.

## Network semantics

- A network is flat: component instances and the connections between them. One runtime executes them.
- Typed and dynamic authoring share one declaration model. Local type, portable schema, contract, provenance, and authority remain distinct. Validate dynamic lookups.
- Processes run cooperatively and hold state within a session. Factories create fresh process state. Support bounded FIFO connections, branches, joins, feedback, and explicit closure. Permit network cycles. A packet or a wake starts work; nothing starts by itself.
- Compile deterministically. Every change compiles the whole network again and issues new handles. Authenticate each bound handle against its exact declaration and compiled network. Authenticate each request against its network session.
- Inspection is passive. Process readiness callbacks run through the runtime, not through inspection. A process instance runs one activation at a time.
- Keep the common component library small. Express application-specific behavior through composition.

## Composition

- The host selects plugin revisions and assigns origins. Selecting a plugin approves its changes to the network; there is no separate permission for a graph edit. Grants cover resources such as files, commands, credentials and storage. Contributions declare patches, dependencies, offers, and imports. Shape equality does not establish a contract claim.
- The host can enable an exact set of contributions within a revision. Inactive contributions do not prepare, compose, or activate. Their offers and imports are unavailable. Required dependencies need explicit selection. Enabling a contribution grants no resources. Every enabled contribution applies, or the build fails.
- The host may place a single offered component definition at a chosen path. Imports, resources and origin checks use that path. Prepared patches and contributions offering multiple units keep their declared paths.
- Dependencies are the only order between patches; there is no numeric priority. Every patch must leave the network valid. Reject missing dependencies and invalid origins. Compose without executing process factories.
- Two contributions may write the same component, connection or public port only if one depends on the other. A splice inserts a component into a connection, and dependent splices of one connection form a chain.
- There is no edit that replaces a component. Offer another component for the same contract, or disconnect the old one and connect a new one.
- A kernel runs one fixed set of plugins from its build until it is dropped. A failed build runs nothing. To change the plugins, build another kernel; the agent does so by restarting. Preview bindings cannot authorize final execution. Hold code and resource leases through the destruction of every independently retained executable value, job, and failure. Release inventory and ownership locks before invoking plugin code. Candidate rejection does not undo external effects.

## Execution and lifecycle

- An activation reserves its input packets once, when it starts. It can emit, wait for a wake and continue, but cannot ask for more input.
- Admit one pending emission per process. Prepare and commit selected fanout atomically. Retry blocked publication without replaying process effects.
- Authenticate owned work tickets. Return refused jobs and completions intact. Preserve the primary typed failure and ordered cleanup failures. Carry execution context across worker handoff.
- Admit, close, settle, capture, and release request scopes explicitly. Requests of one session share its queues, so a slow request can hold up the others; use a session per independent conversation. A component's factory chooses when its inputs are ready: any port, every port, or a policy of its own. By default a process sees only the head of each queue. A correlated policy takes the packets of one request from behind those of others, in their order. Packets outside a request keep the queue order. A failed or cancelled request restarts the processes that it occupied.
- Respect queue capacity. Drain accepted packets before end of stream (EOS). Account for disposal separately from success. Distinguish runnable, waiting, quiescent, and terminal states. Current inspection is not a proof of future progress.
- Fail fast on session contention and callback or worker reentry. The host cannot prevent application-owned lock cycles or non-yielding callbacks.

### Lifecycle decisions

| Policy | Requirement |
| --- | --- |
| Leased code | Retained kernel, session and job capabilities keep the code of their plugins alive. |
| Cooperative supervision | The session sets no deadline for a job. The host that runs the job limits its time. Do not promise worker preemption, effect rollback, or forced reclamation. |
| Restart and persist | Start a successor with fresh process state. Preserve continuity through compatible durable grants. Reject incompatible schemas. Live migration, fencing, and exclusive successor writers are out of scope. |
| Trusted native code | Run trusted Rust plugins in-process. Neither untrusted-code isolation nor a dynamic-library ABI is in scope. |

## Storage

Issue stable logical identities independent of physical paths. Resolve them to authorized resources explicitly. Support versioned reads, atomic compare-and-exchange, and revisions that cannot be reused after deletion and recreation within a backend lifetime. Validate durable schema compatibility. Publish invalidations only after successful writes or commits. Bound observation queues and report overflow explicitly. Let consumers decide how to refresh. A resource request does not grant access.

## Agent composition

Start with executable mocks. Exercise real contribution selection, extension, event attachment, cancellation, failure, feedback, and lease ownership before integrating production tools or models.

- Basic harness: accept requests, invoke a model, stream output, dispatch tools, return tool results to the model, and observe completion. Compose the agent loop as a network rather than an opaque process.
- A prompt carries the turn's model context through the graph. The loop starts it with the selected tools and skills. Other plugins add to it or trim it before it reaches the model, so a provider needs no context source of its own.
- Advanced (P2) starts from the Basic (P1) composition. With the same resource grants, every Basic plugin, authentication method, tool, and codec remains available. Additional plugins may refine a flow, for example by limiting the model context while preserving the full journal. Access to further resources still requires an explicit host grant. Reject ambiguous contributions.
- A session service owns the open sessions of a process, below every frontend. Each session has its own composition, journal, message queue and driver. Frontends and session plugins use the same calls to send messages, cancel turns and follow events.
- Agent Client Protocol (ACP): make it an optional client of the session service for both harnesses. Translate protocol requests into messages and session events into protocol updates. Keep protocol handling outside the scheduler. Offer clients a passive view of a session's compiled network, without payloads.
- Bind durable history to its session, workspace, selected provider and model, and tool grants before replay or admission. Require explicit host adoption of populated, unbound journals. Adoption cannot change a stored binding.
- Admit and cancel ACP prompts independently across sessions. Within a session admit one prompt at a time, queue the others and retain ownership of any cancelled native job until it returns.
- A session can start others, through a session plugin that the host selected. The host decides which accounts, models and files a started session gets. It limits their number, parallel turns, turns without the user and tokens. Stopping a session stops the sessions it started. A started session cannot start others.
- The user can close a session. That stops it and the sessions it started, and frees what they hold. They stay stored and can be opened again. A started session closes only with its parent.
- Sessions exchange messages only through the session that started them. A message keeps its origin, so a frontend never shows it as the user's. The user can open every session and write to it.
- Only the host moves write access between sessions that share a worktree, commits their work and decides that a review has ended. No model output can do that.
- An interrupted attempt with an unknown tool outcome normally waits for the user's review. A host may acknowledge it itself if it confines every effect to state that the next turn can inspect, such as other sessions or a private worktree. The model is told that the outcome is unknown.
- Native and ACP frontends use the same host turn limits. Output bytes, tool calls, consecutive jobs without model progress, and total jobs are independently opt-in. A host that enables a tool limit enforces it before recording and forwarding a new intent. Count output bytes independently of stream fragmentation.

- An account is signed out, signing in, signed in or rejected. If it cannot be checked, for example offline, say so and never call it signed out. An account has at most one sign-in in progress. A new one, or any other change to the account, cancels it, and its client is told.

Keep provider selection, credentials, and durable application state outside Graph.

- The launcher loads plugins and runs the subcommands they contribute; it knows no agent, provider or protocol. Two plugins cannot provide the same subcommand.
- Select launcher plugins from a declarative manifest at build time. Default plugins are ordinary entries that can be removed. Adding a provider for an existing protocol must not require Rust changes. Providers refer to protocols by ID; neither depends on the crate of the other.

- Record a durable tool attempt before dispatch and its checked outcome before model continuation. Preserve incomplete attempts after failure, cancellation, or process exit. An absent outcome remains unknown. An interrupted attempt whose tool outcomes are all recorded needs no review: the next turn is told of it. If a dispatched tool has no outcome, require explicit recovery review before another turn. Review does not retry tools or fence outstanding native effects.

- Use maintained upstream Rust crates for standard protocol implementations and provider API clients wherever they satisfy the required contract. Keep dependencies in the adapter/application layer; Phenix owns authority, lifecycle, and translation into its native contracts. A handwritten standard protocol requires a documented gap in suitable crates. Verify explicit credentials and endpoints, bounded work, cancellation, error handling, and tool correlation before replacing an adapter. Remove superseded implementations; do not add compatibility fallbacks.
- A host may bind provider-format adapters published alongside selected tool offers. Key each mapping by environment, tool offer and complete native schema. Retain the contributing revision through adapter use and escaping failures. Historical encoding grants no execution authority.
- Discover model capabilities by the exact offer identity within its plugin revision. A revision can advertise several profiles. Resolve explicit host selection without implicit provider priority. Publish provider-reported usage and independent quota/reset observations through common application types; missing values remain unknown. Accounting is not authorization or an automatic retry policy.

## Performance and progress requirements

These requirements retain the scope of the original acceptance findings. Track implementation status in issues and PRs, not here.

| Finding | Acceptance requirement |
| --- | --- |
| H4 | The scheduler looks at every process after each step. Measure latency on representative networks before making it selective, and then only with sound invalidation. |
| H6 | Establish representative latency, throughput, allocation, live-memory, and concurrency budgets. Local measurements alone do not establish a portable service-level objective. |
| H7 | Define supported independent progress, state and effect continuity, capture backpressure, and resource bounds before choosing shared state or independent sessions. |

## Acceptance

Use tests for public contracts, actual mock networks, negative paths, stale authority, backpressure, cancellation, cleanup, and retained leases. Use oracles for selector equivalence, bounded interleaving models for concurrency, and paired benchmarks for performance claims. Test open extension contracts with independently authored implementations using only public APIs. Compare equivalent default, preset, and explicit configurations, including resolution, authorization, failure, and cleanup. Exercise default and no-default feature builds. Do not claim more than the tests and exact-head CI establish.
