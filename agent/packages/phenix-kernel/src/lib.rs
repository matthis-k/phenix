//! Build a set of plugins into one running network.
//!
//! The kernel resolves plugin contributions, builds the network from their
//! patches, and leases a persistent `NetworkSession` without holding the ownership
//! mutex through plugin callbacks. Contending session access fails fast.
//! A built kernel is running, and its plugins stay the same until it is dropped.
//! To change them, build another kernel. The kernel adds no scheduler. Native Rust
//! plugins are not a sandbox or a dynamic ABI.
//!
//! ## Composer Registration
//!
//! One authoring object registers its composer and offer/import metadata atomically.
//! The destination registrar supplies the owner; authors never repeat producer or
//! consumer keys. The private registered payload is not another public authoring API.
//!
//! ```rust,ignore
//! Contribution::new("service", static_patch)
//!     .after([Key::new("dependency-plugin", "main")])
//!     .prepare(|candidate| Ok(CandidateArtifacts::default()))
//!     .offer("service-offer", "actual-service-path", definition_key)
//!     .import("dependency", dependency_definition_key)
//!     .register(registrar)?;
//! ```
//!
//! Repeated `after` calls append. Offers/imports accumulate; duplicate IDs reject the
//! entire bundle without installing a composer, metadata or reserved names. A repeated
//! `prepare` replaces the authoring callback. Offer/import IDs retain owner-wide,
//! per-kind namespaces, so host `ImportPolicy` keys do not change. Distinct offer IDs
//! remain distinct providers even if one composer creates both. No public standalone
//! offer/requirement records or `Registrar::add(kernel::Contribution)` route remain.
//!
//! ## Candidate Artifacts
//!
//! ```rust,ignore
//! pub type Prepare = dyn Fn(&CandidateContext<'_>)
//!     -> Result<CandidateArtifacts, CallbackError> + Send + Sync;
//! pub struct CandidateArtifacts {
//!     pub patch: Option<NetworkPatch>, // Replaces the static patch for this candidate.
//!     pub export: Option<Box<dyn Any + Send + Sync>>,
//! }
//! ```
//!
//! `CandidateArtifacts::default()` and `export(value)` provide
//! single-slot registration with duplicate detection. The prepare callback receives
//! read-only `CandidateContext` with `import(id)` metadata and
//! `bind_import(id)` scoped projection, never a raw compiled topology or mutable
//! candidate/builder. It may construct its own definitions or an owned patch. Replay
//! is exclusively native `Composer` work. Self-imports are checked against a compiled,
//! preview of the static patch; they cannot certify fabricated shapes.
//!
//! Host `BuildOptions` contains `imports: ImportPolicy` and
//! `execution: SessionOptions`. Enabling a contribution approves its writes.
//! Host `inspect_network: BTreeSet<Key>` is a separate default-deny read grant.
//! A preparation callback may call `inspect_network()` only with an exact host
//! grant; this preserves trusted compiled exports without exposing all topology
//! to ordinary declared-import consumers.
//! Every registered prefix must be valid on its own. Limits do not preempt all
//! callbacks: ordinary preparation runs before main registration; self-import preview
//! failure runs before that contribution's preparation. External callback effects are
//! not rolled back.
//! Host `planning_limits: phenix_graph::compose::PlanningLimits` defaults to
//! `max_units: 1_000_000`. Its consumed counter is shared across
//! all main prefix admissions and self-import previews in one build. A larger
//! finite allowance may be required; consult `phenix_graph::compose::PlanningLimits`.
//! Logical units include composition registry/text/dependency/footprint/index,
//! ancestry and manifest construction, with charges before growth. They
//! exclude incoming registration construction, catalog/import matching, callback and
//! artifact/lease bookkeeping, final offer validation, replay, base/network copying
//! and compiler work. This is not a total build-work, byte or wall-clock cap.
//! `PlanningBudgetExceeded` is preserved as a typed composition error. Planning
//! exhaustion fails the build and disposes of prepared artifacts. Retry is an
//! explicit new build scope, not an
//! internal counter reset. Prefix validation and callback observations remain intact;
//! later contributions cannot repair an invalid prefix by batching the build.
//! The dispatcher is selected in `execution.dispatcher`; a snapshot code
//! lease is added without discarding an application-provided lease.
//!
//! Side-effect-only processes declare no outputs. Intentionally unconnected emissions
//! require explicit `execution.discard_outputs` entries naming the physical process
//! path and output; the kernel does not silently grant discard permission.
//!
//! ## Contracts
//!
//! - `ContractDefinition { id, contract: phenix_graph::contract::Contract }`.
//! - `.offer(id, unit, definition_key)` advertises an actual component path owned by
//!   this composer; the internal producer key is derived during registration.
//! - `.import(id, definition_key)` declares a local requirement for this composer.
//! - `ImportPolicy { selections, allow, deny }` is host-owned; denial wins and unknown policy keys reject.
//!
//! Missing, ambiguous, incompatible, foreign-owner and sibling-producer offers fail
//! closed. All definitions and all offers, including unused entries, are checked.
//! Each producing contribution receives an exact child `GraphOrigin` within its
//! leased plugin revision. Final validation uses `compiled.inspect(path).origin`,
//! `compiled.check_implementation(path, &contract)` and the native contract catalog.
//! An origin is provenance, not a code lease.
//!
//! `ResolvedImport::bind(&CompiledNetwork) -> Result<BoundComponent<'_>, NetworkError>`
//! uses the actual native path/checker and returns only contract-visible ports.
//! Local ports require Rust type identity. Wire ports require complete matching
//! schema identities, allowing independent Rust implementations and codecs. Matching
//! shape alone is not semantic membership, nor does schema equality prove codec honesty.
//!
//! ## Sessions
//!
//! - `inject(&self, input: &str, value: Value) -> Result<(), InjectionError>` admits exactly one value and returns its ownership on failure.
//! - `inject_key(&self, InputKey<T>, T)` pairs a public input name with its payload;
//!   local and encoded keys preserve their modes. Conversion precedes session access,
//!   and failure returns the constructed Value.
//! - `with_session<R>(&self, impl FnOnce(&mut NetworkSession) -> R) -> Result<R, SessionAccessError>` permits native requests, captures, completions and wakes.
//! - `run_steps(&self, budget: usize) -> Result<RunReport, SessionAccessError>` executes bounded native steps through the actual dispatcher and worker execution guards.
//! - `compiled()` exposes immutable native declarations; `export::<T>(&Key)` retrieves a candidate-owned artifact.
//!
//! Portless processes need an explicit
//! `Edit::AddSource` or `NetworkBuilder::start`, never an implicit trigger.
//!
//! The kernel combines exact snapshot leases with any application-provided lease,
//! then applies the same lease to native compiled declarations and the session.
//! Candidate-context compiled views are leased before callbacks can export or clone
//! them. Detached `compiled()` clones, exported compiled views, extracted factories,
//! spawned processes and independently started sessions retain those leases after
//! kernel teardown. Native queued packets, captured/cloned values, owned jobs and
//! completions retain their leases through payload/process destruction as well.
//!
//! Escaping preparation errors own their code/application lease, not merely their
//! containing build error.
//! Moving a cause out of an error preserves the lease. The private wrapper delegates
//! formatting and exposes the original concrete cause through `Error::source`; walk
//! the source chain to downcast rather than assuming a fixed depth. The original
//! cause drops before its lease. Retaining an error intentionally delays plugin code
//! teardown even after its failed build has been released.
mod bound;
mod build;
mod config_error;
mod exclusive;
pub mod plugin_binding;
pub use config_error::{CandidateError, ConfigurationError, DefinitionRole};

use exclusive::{ExclusiveLease, ExclusiveSlot};
use phenix_graph::{
    Value,
    compose::{Composer, Footprint, NetworkPatch, PlanningLimits, Registration},
    contract::Contract,
    network::{BoundComponent, CompiledNetwork, NetworkBuilder, NetworkError},
    process::{ProcessDispatcher, ProcessExecutionGuard},
    runtime::{InjectionError, NetworkSession, RunReport, SessionOptions},
};
pub use phenix_plugin::CallbackError;
use phenix_plugin::{ContributionHandle, PluginSnapshot, lease_callback_error};
use std::{
    any::Any,
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    ops::{Deref, DerefMut},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

thread_local! {
    static ACTIVE_SESSION_KERNELS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}
static NEXT_KERNEL_SESSION_ID: AtomicUsize = AtomicUsize::new(1);

fn next_kernel_session_id() -> usize {
    NEXT_KERNEL_SESSION_ID
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
        .expect("kernel session identity exhausted")
}

/// Globally qualified contribution identity, ordered lexically by owner then id.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key {
    pub owner: String,
    pub id: String,
}

impl Key {
    pub fn new(owner: impl Into<String>, id: impl Into<String>) -> Self {
        Self {
            owner: owner.into(),
            id: id.into(),
        }
    }
}

pub type Prepare =
    dyn Fn(&CandidateContext<'_>) -> Result<CandidateArtifacts, CallbackError> + Send + Sync;

/// Owned selection metadata. Projection uses the graph's authoritative contract checker.
#[derive(Clone, Debug)]
pub struct ResolvedImport {
    pub offer: Key,
    pub producer: Key,
    unit: String,
    contract: Contract,
}

impl ResolvedImport {
    pub fn bind<'g>(
        &self,
        network: &'g CompiledNetwork,
    ) -> Result<BoundComponent<'g>, NetworkError> {
        network.bind(&self.unit, &self.contract)
    }
}

/// Declared-import-scoped view provided to a plugin's preparation callback.
/// The complete compiled topology is hidden unless the host explicitly grants inspection.
///
/// ```compile_fail
/// use phenix_kernel::CandidateContext;
/// fn inspect_all(context: &CandidateContext<'_>) {
///     let _ = context.compiled.inputs();
/// }
/// ```
pub struct CandidateContext<'a> {
    compiled: &'a CompiledNetwork,
    imports: &'a BTreeMap<String, ResolvedImport>,
    can_inspect_network: bool,
}

#[derive(Default)]
pub struct CandidateArtifacts {
    /// Optional candidate-specific replacement for the contribution's patch.
    pub patch: Option<NetworkPatch>,
    pub export: Option<Box<dyn Any + Send + Sync>>,
}

impl CandidateArtifacts {
    /// Export one typed value owned by this candidate and scoped to its contribution key.
    /// Bundle multiple values in a struct; retrieve it through Kernel::export.
    pub fn export<T: Send + Sync + 'static>(&mut self, value: T) -> Result<(), CallbackError> {
        if self.export.is_some() {
            return Err(CandidateError::ExportAlreadyRegistered.into());
        }
        self.export = Some(Box::new(value));
        Ok(())
    }
}

impl CandidateContext<'_> {
    /// Lower an authenticated preview endpoint into symbolic composition data.
    /// The resulting compilation must issue fresh execution handles.
    pub fn expose_bound_input<T>(
        &self,
        name: impl Into<String>,
        targets: &[phenix_graph::BoundInput<T>],
        capacity: std::num::NonZeroUsize,
    ) -> Result<phenix_graph::compose::Edit, NetworkError> {
        phenix_graph::compose::Edit::expose_bound_input(self.compiled, name, targets, capacity)
    }

    pub fn expose_bound_output<T>(
        &self,
        name: impl Into<String>,
        from: &phenix_graph::BoundOutput<T>,
    ) -> Result<phenix_graph::compose::Edit, NetworkError> {
        phenix_graph::compose::Edit::expose_bound_output(self.compiled, name, from)
    }

    /// Lower imported immediate-child boundaries into an existing nested export edit.
    pub fn expose_nested_bound_input<T>(
        &self,
        parent: impl Into<String>,
        name: impl Into<String>,
        targets: &[phenix_graph::BoundInput<T>],
        capacity: std::num::NonZeroUsize,
    ) -> Result<phenix_graph::compose::Edit, NetworkError> {
        phenix_graph::compose::Edit::expose_nested_bound_input(
            self.compiled,
            parent,
            name,
            targets,
            capacity,
        )
    }

    pub fn expose_nested_bound_output<T>(
        &self,
        parent: impl Into<String>,
        name: impl Into<String>,
        from: &phenix_graph::BoundOutput<T>,
    ) -> Result<phenix_graph::compose::Edit, NetworkError> {
        phenix_graph::compose::Edit::expose_nested_bound_output(self.compiled, parent, name, from)
    }

    /// Connect an imported preview output to a newly authored symbolic input.
    /// The composer validates the destination.
    pub fn connect_bound_output<T>(
        &self,
        from: &phenix_graph::BoundOutput<T>,
        to: impl Into<phenix_graph::network::PortPath>,
        capacity: std::num::NonZeroUsize,
    ) -> Result<phenix_graph::compose::Edit, NetworkError> {
        Ok(phenix_graph::compose::Edit::connect(
            from.symbolic_path(self.compiled)?.clone(),
            to,
            capacity,
        ))
    }

    /// Connect a newly authored symbolic output to an authenticated import.
    /// Replay still checks the source and the exact host write grant.
    pub fn connect_bound_input<T>(
        &self,
        from: impl Into<phenix_graph::network::PortPath>,
        to: &phenix_graph::BoundInput<T>,
        capacity: std::num::NonZeroUsize,
    ) -> Result<phenix_graph::compose::Edit, NetworkError> {
        Ok(phenix_graph::compose::Edit::connect(
            from,
            to.symbolic_path(self.compiled)?.clone(),
            capacity,
        ))
    }

    /// Bind a typed port directly through a declared import.
    pub fn import_input<T: 'static>(
        &self,
        id: &str,
        key: phenix_graph::InputKey<T>,
    ) -> Result<phenix_graph::BoundInput<T>, CallbackError> {
        Ok(self.bind_import(id)?.input_key(key)?)
    }

    pub fn import_output<T: 'static>(
        &self,
        id: &str,
        key: phenix_graph::OutputKey<T>,
    ) -> Result<phenix_graph::BoundOutput<T>, CallbackError> {
        Ok(self.bind_import(id)?.output_key(key)?)
    }

    /// Look up only this contribution's declared imports. The result owns its
    /// metadata so callers can retain provider and offer identities.
    pub fn import(&self, id: &str) -> Result<ResolvedImport, CallbackError> {
        self.imports
            .get(id)
            .cloned()
            .ok_or_else(|| CandidateError::UndeclaredImport { id: id.into() }.into())
    }

    /// Project only a declared import using the graph's authoritative contract
    /// and type checks. Unrelated compiled topology is not available here.
    pub fn bind_import(&self, id: &str) -> Result<BoundComponent<'_>, CallbackError> {
        let imported = self
            .imports
            .get(id)
            .ok_or_else(|| CandidateError::UndeclaredImport { id: id.into() })?;
        imported.bind(self.compiled).map_err(Into::into)
    }

    /// Full immutable topology inspection requires an explicit, exact
    /// contribution grant in the host's BuildOptions. Not a sandbox boundary.
    pub fn inspect_network(&self) -> Result<&CompiledNetwork, CallbackError> {
        if self.can_inspect_network {
            Ok(self.compiled)
        } else {
            Err(CandidateError::InspectionNotGranted.into())
        }
    }
}

/// A reusable declared import identity. The host still selects and authorizes
/// its provider. The same descriptor declares the requirement and binds it.
pub struct ImportSpec {
    id: &'static str,
    owner: &'static str,
    contract: &'static str,
}

impl ImportSpec {
    pub const fn new(id: &'static str, owner: &'static str, contract: &'static str) -> Self {
        Self {
            id,
            owner,
            contract,
        }
    }

    pub fn declare(&self, contribution: Contribution) -> Contribution {
        contribution.import(self.id, Key::new(self.owner, self.contract))
    }

    pub fn bind<'a>(
        &self,
        context: &'a CandidateContext<'_>,
    ) -> Result<BoundComponent<'a>, CallbackError> {
        context.bind_import(self.id)
    }
}

/// Declarative composer authoring. Register the composer and its offers/imports
/// together; producer and consumer identities are derived from the registrar.
/// This builder has no mutable candidate access.
///
/// Stage an ordinary native patch with the same registration path used for
/// composers with offers/imports. The host still builds it:
/// ```
/// use phenix_graph::{ComponentDef, compose::{Edit, NetworkPatch}};
/// use phenix_kernel::Contribution;
/// use phenix_plugin::Registrar;
/// use std::sync::Arc;
/// let mut registrar = Registrar::new("example")?;
/// Contribution::new("map", NetworkPatch::new([Edit::Add {
///     path: "map".into(),
///     definition: Arc::new(ComponentDef::map(|value: i64| value + 1)),
/// }])).register(&mut registrar)?;
/// assert_eq!(registrar.finish().keys().count(), 1);
/// # Ok::<(), phenix_plugin::Failure>(())
/// ```
///
/// The authoring builder is not a standalone plugin payload:
/// ```compile_fail
/// use phenix_graph::compose::NetworkPatch;
/// use phenix_kernel::Contribution;
/// use phenix_plugin::Registrar;
/// let mut registrar = Registrar::new("plugin").unwrap();
/// registrar.add(Contribution::new("service", NetworkPatch::new([]))).unwrap();
/// ```
/// Standalone ownership-bearing metadata is no longer a public authoring route:
/// ```compile_fail
/// use phenix_kernel::{NetworkOffer, ContractRequirement};
/// ```
pub struct Contribution {
    inner: RegisteredContribution,
    offers: Vec<(String, String, Key)>,
    imports: Vec<(String, Key)>,
}

impl Contribution {
    pub fn new(id: impl Into<String>, patch: NetworkPatch) -> Self {
        Self {
            inner: RegisteredContribution {
                id: id.into(),
                requires: Vec::new(),
                body: StaticBody::Patch(patch),
                prepare: None,
            },
            offers: Vec::new(),
            imports: Vec::new(),
        }
    }

    /// Construct a contribution whose patch is prepared from resolved imports.
    pub fn dynamic(
        id: impl Into<String>,
        prepare: impl Fn(&CandidateContext<'_>) -> Result<NetworkPatch, CallbackError>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self::new(id, NetworkPatch::new([])).prepare_patch(prepare)
    }

    /// Declare an import using its reusable descriptor.
    pub fn require(self, import: &ImportSpec) -> Self {
        import.declare(self)
    }

    /// Register a component and its checked contract offer as one declaration.
    /// The host may place a single offered definition at an explicit path.
    /// Adding a preparation callback or another offer fixes the declared paths.
    /// Final contract and origin checks still apply.
    pub fn offered_component(
        id: impl Into<String>,
        path: impl Into<String>,
        offer: impl Into<String>,
        contract_key: Key,
        contract: &phenix_graph::Contract,
        definition: phenix_graph::ComponentDef,
    ) -> Result<Self, phenix_plugin::Failure> {
        let path = path.into();
        let definition = definition.claim(contract).map_err(|error| {
            phenix_plugin::Failure::with_source(
                phenix_plugin::Code::SchemaRejected,
                "component does not satisfy offered contract",
                Box::new(error),
            )
        })?;
        let offer = offer.into();
        let mut contribution = Self::new(id, NetworkPatch::new([]));
        contribution.inner.body = StaticBody::Component {
            offer: offer.clone(),
            definition: Arc::new(definition),
        };
        Ok(contribution.offer(offer, path, contract_key))
    }

    /// Prepare only a candidate patch, without manually constructing empty
    /// activation and export slots. The canonical prepare path is unchanged.
    pub fn prepare_patch(
        self,
        prepare: impl Fn(&CandidateContext<'_>) -> Result<NetworkPatch, CallbackError>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.prepare(move |context| {
            Ok(CandidateArtifacts {
                patch: Some(prepare(context)?),
                ..Default::default()
            })
        })
    }

    /// Append explicit composer dependencies.
    pub fn after(mut self, dependencies: impl IntoIterator<Item = Key>) -> Self {
        self.inner.requires.extend(dependencies);
        self
    }

    /// Set candidate preparation, replacing any previously authored callback.
    pub fn prepare(
        mut self,
        prepare: impl Fn(&CandidateContext<'_>) -> Result<CandidateArtifacts, CallbackError>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.inner.prepare = Some(Box::new(prepare));
        self
    }

    /// Advertise an actual unit created by this composer. All offers are checked.
    pub fn offer(mut self, id: impl Into<String>, unit: impl Into<String>, contract: Key) -> Self {
        self.offers.push((id.into(), unit.into(), contract));
        self
    }

    /// Declare an import whose provider is selected only by the trusted host.
    pub fn import(mut self, id: impl Into<String>, contract: Key) -> Self {
        self.imports.push((id.into(), contract));
        self
    }

    /// Atomically admit this composer and its metadata in the existing owner-wide
    /// namespaces. Failure installs no entries and reserves no names.
    pub fn register(
        self,
        registrar: &mut phenix_plugin::Registrar,
    ) -> Result<(), phenix_plugin::Failure> {
        let key = Key::new(registrar.owner(), &self.inner.id);
        let mut bundle = phenix_plugin::Registrar::new(registrar.owner())?;
        let placeable = matches!(self.inner.body, StaticBody::Component { .. })
            && self.inner.prepare.is_none()
            && self.offers.len() == 1;
        bundle.add(self.inner)?;
        for (id, unit, contract) in self.offers {
            bundle.add(NetworkOffer {
                id,
                producer: key.clone(),
                unit,
                contract,
                placeable,
            })?;
        }
        for (id, contract) in self.imports {
            bundle.add(ContractRequirement {
                id,
                consumer: key.clone(),
                contract,
            })?;
        }
        registrar.merge(bundle.finish())
    }
}

enum StaticBody {
    Patch(NetworkPatch),
    Component {
        offer: String,
        definition: Arc<phenix_graph::ComponentDef>,
    },
}

struct RegisteredContribution {
    id: String,
    requires: Vec<Key>,
    body: StaticBody,
    prepare: Option<Box<Prepare>>,
}

impl phenix_plugin::Contribution for RegisteredContribution {
    const KIND: &'static str = "kernel.contribution";
    fn id(&self) -> &str {
        &self.id
    }
}

/// A reusable graph-owned contract definition. The registration id is local to
/// the defining plugin; the contract itself owns its semantic identity.
pub struct ContractDefinition {
    pub id: String,
    pub contract: Contract,
}

impl phenix_plugin::Contribution for ContractDefinition {
    const KIND: &'static str = "network.contract";
    fn id(&self) -> &str {
        &self.id
    }
}

/// An offer names an actual unit, never a purported implementation shape.
/// Every offer is checked after all composition, including unused offers.
#[derive(Clone)]
struct NetworkOffer {
    id: String,
    /// Exact contribution responsible for creating the offered unit.
    producer: Key,
    unit: String,
    contract: Key,
    placeable: bool,
}

impl phenix_plugin::Contribution for NetworkOffer {
    const KIND: &'static str = "network.offer";
    fn id(&self) -> &str {
        &self.id
    }
}

/// Read-only offer metadata from a selected plugin revision. This is neither
/// a checked compiled binding nor a grant. Candidate construction still
/// validates every offer, its contract and exact producer origin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OfferedComponent {
    pub offer: Key,
    pub producer: Key,
    pub path: String,
    pub contract: Key,
    /// The host can choose this single component's path at composition time.
    pub placeable: bool,
}

/// Inspect the declared offers of one staged or loaded plugin snapshot.
/// The host decides which snapshots and contracts are eligible for selection.
pub fn component_offers(snapshot: &PluginSnapshot) -> Vec<OfferedComponent> {
    snapshot
        .keys()
        .filter(|(_, kind, _)| *kind == "network.offer")
        .filter_map(|(_, _, id)| snapshot.get::<NetworkOffer>(id))
        .map(|offer| OfferedComponent {
            offer: Key::new(snapshot.name(), &offer.id),
            producer: offer.producer.clone(),
            path: offer.unit.clone(),
            contract: offer.contract.clone(),
            placeable: offer.placeable,
        })
        .collect()
}

/// A local declarative import. Only the trusted host can select its provider.
struct ContractRequirement {
    id: String,
    consumer: Key,
    contract: Key,
}

/// Trusted host decisions, never plugin contributions. Denial wins over allowance.
#[derive(Clone, Debug, Default)]
pub struct ImportPolicy {
    pub selections: BTreeMap<Key, Key>,
    /// If present, only these (requirement, offer) pairs are eligible.
    pub allow: Option<BTreeSet<(Key, Key)>>,
    pub deny: BTreeSet<(Key, Key)>,
}

/// Trusted import selection, composition limits and native session options.
#[derive(Default)]
pub struct BuildOptions {
    pub imports: ImportPolicy,
    /// Explicit paths by offer identity. Only enabled, placeable offers accept
    /// overrides. Resources must be granted at the resulting path.
    pub component_placements: BTreeMap<Key, String>,
    /// Exact contributions to prepare and compose. None selects every registered
    /// contribution; Some selects only these keys. Dependencies must also be
    /// selected explicitly. Selection never supplies resource grants.
    /// Offers and requirements of inactive contributions are unavailable.
    /// A selected contribution is never skipped: a conflict fails the build.
    pub enabled_contributions: Option<BTreeSet<Key>>,
    /// Cumulative logical composition planning policy for this entire build,
    /// including every prefix and self-import preview. Not a total work/time cap.
    pub planning_limits: PlanningLimits,
    /// Native session options. The kernel adds its mandatory guards and snapshot leases.
    pub execution: SessionOptions,
    /// Exact contributions allowed to inspect the entire compiled candidate
    /// during preparation. Empty by default.
    pub inspect_network: BTreeSet<Key>,
}

/// Registered composer identities in this leased revision, without executing
/// preparation callbacks. Metadata contributions are not composers.
pub fn contribution_keys(snapshot: &PluginSnapshot) -> BTreeSet<Key> {
    snapshot
        .keys()
        .filter(|(_, kind, _)| *kind == "kernel.contribution")
        .map(|(_, _, id)| Key::new(snapshot.name(), id))
        .collect()
}

impl BuildOptions {
    /// Set the runtime dispatcher in the canonical session options.
    pub fn with_dispatcher(mut self, dispatcher: Arc<dyn ProcessDispatcher>) -> Self {
        self.execution.dispatcher = dispatcher;
        self
    }
}

/// Why a host-selected offer is not eligible for an import.
#[derive(Debug)]
pub enum IneligibleReason {
    IncompatibleContract(Box<phenix_graph::interface::InterfaceError>),
    DeniedByPolicy,
}

impl std::fmt::Display for IneligibleReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::IncompatibleContract(cause) => {
                write!(f, "offer advertising an incompatible contract: {cause}")
            }
            Self::DeniedByPolicy => f.write_str("offer denied by host eligibility policy"),
        }
    }
}

#[derive(Debug)]
pub enum ResolutionError {
    Session(phenix_graph::Failure),
    CompositionSetup(Box<phenix_graph::ComposeError>),
    DuplicateOwner(String),
    Invalid(Box<ConfigurationError>),
    ConflictingDefinition {
        definition: Key,
        contract: String,
    },
    Composition {
        contribution: Key,
        cause: CallbackError,
    },
    /// Two contributions write the same part of the network, and neither
    /// depends on the other. Order them with `Contribution::after`.
    Conflict {
        first: Key,
        second: Key,
        footprint: Box<Footprint>,
    },
    Compilation {
        cause: NetworkError,
    },
    MissingUnit {
        offer: Key,
        unit: String,
        cause: Box<NetworkError>,
    },
    WrongOrigin {
        offer: Key,
        producer: Box<Key>,
        unit: String,
    },
    Interface {
        offer: Option<Key>,
        unit: String,
        cause: Box<NetworkError>,
    },
    Missing {
        requirement: Key,
        contract: Key,
    },
    Ambiguous {
        requirement: Key,
        offers: Vec<Key>,
    },
    Ineligible {
        requirement: Key,
        offer: Key,
        reason: IneligibleReason,
    },
    Cycle(Vec<Key>),
}

impl std::fmt::Display for ResolutionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Session(failure) => write!(f, "native session startup: {failure}"),
            Self::DuplicateOwner(owner) => write!(f, "duplicate snapshot owner: {owner}"),
            Self::Invalid(error) => error.fmt(f),
            Self::CompositionSetup(error) => error.fmt(f),
            Self::ConflictingDefinition {
                definition,
                contract,
            } => write!(
                f,
                "conflicting contract definition at {definition:?}: {contract}"
            ),
            Self::Composition {
                contribution,
                cause,
            } => write!(f, "composition of {contribution:?}: {cause}"),
            Self::Conflict {
                first,
                second,
                footprint,
            } => write!(
                f,
                "{first:?} and {second:?} both change {footprint:?}, and neither depends on the other"
            ),
            Self::Compilation { cause } => cause.fmt(f),
            Self::MissingUnit { offer, unit, .. } => {
                write!(f, "compiled unit not found for offer {offer:?}: {unit}")
            }
            Self::WrongOrigin {
                offer,
                producer,
                unit,
            } => write!(
                f,
                "offer {offer:?} at {unit}: producer ownership origin mismatch: {producer:?}; contribution generation origin mismatch"
            ),
            Self::Interface { offer, unit, cause } => match offer {
                Some(offer) => write!(f, "compiled offer {offer:?} at {unit}: {cause}"),
                None => write!(f, "host/graph contract catalog conflict: {cause}"),
            },
            Self::Missing {
                requirement,
                contract,
            } => write!(
                f,
                "missing eligible offer for requirement {requirement:?}: {contract:?}"
            ),
            Self::Ambiguous {
                requirement,
                offers,
            } => write!(f, "ambiguous requirement {requirement:?}: {offers:?}"),
            Self::Ineligible {
                requirement,
                offer,
                reason,
            } => write!(
                f,
                "ineligible selection for requirement {requirement:?}, offer {offer:?}: {reason}"
            ),
            Self::Cycle(keys) => write!(f, "contribution dependency cycle: {keys:?}"),
        }
    }
}

impl std::error::Error for ResolutionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Session(failure) => Some(failure),
            Self::CompositionSetup(error) => Some(error.as_ref()),
            Self::Invalid(error) => Some(error.as_ref()),
            Self::Compilation { cause } => Some(cause),
            Self::Interface { cause, .. } => Some(cause.as_ref()),
            Self::MissingUnit { cause, .. } => Some(cause.as_ref()),
            Self::Composition { cause, .. } => Some(cause.as_ref()),
            Self::Ineligible {
                reason: IneligibleReason::IncompatibleContract(cause),
                ..
            } => Some(cause.as_ref()),
            _ => None,
        }
    }
}

impl From<ConfigurationError> for ResolutionError {
    fn from(error: ConfigurationError) -> Self {
        Self::Invalid(Box::new(error))
    }
}

impl phenix_plugin::Contribution for ContractRequirement {
    const KIND: &'static str = "network.requirement";
    fn id(&self) -> &str {
        &self.id
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionAccessError {
    Reentrant,
    Busy,
}
impl std::fmt::Display for SessionAccessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Reentrant => "reentrant access to the same kernel session",
            Self::Busy => "kernel session busy",
        })
    }
}
impl std::error::Error for SessionAccessError {}

struct SessionLease<'a> {
    lease: ExclusiveLease<'a, NetworkSession>,
    notify_on_drop: bool,
}

impl SessionLease<'_> {
    fn notify_on_drop(&mut self) {
        self.notify_on_drop = true;
    }
}

impl Deref for SessionLease<'_> {
    type Target = NetworkSession;

    fn deref(&self) -> &Self::Target {
        &self.lease
    }
}

impl DerefMut for SessionLease<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.lease
    }
}

impl Drop for SessionLease<'_> {
    fn drop(&mut self) {
        let notifier = self.notify_on_drop.then(|| self.lease.notifier());
        self.lease.release();
        if let Some(notifier) = notifier {
            notifier.notify();
        }
    }
}

struct ActiveSessionCall {
    identity: usize,
    registered: bool,
}

impl ActiveSessionCall {
    fn enter(identity: usize) -> Result<Self, ()> {
        ACTIVE_SESSION_KERNELS.with(|active| {
            let mut active = active.borrow_mut();
            if active.contains(&identity) {
                Err(())
            } else {
                active.push(identity);
                Ok(Self {
                    identity,
                    registered: true,
                })
            }
        })
    }

    fn inherit(identity: usize) -> Self {
        ACTIVE_SESSION_KERNELS.with(|active| {
            let mut active = active.borrow_mut();
            if active.contains(&identity) {
                Self {
                    identity,
                    registered: false,
                }
            } else {
                active.push(identity);
                Self {
                    identity,
                    registered: true,
                }
            }
        })
    }
}

impl Drop for ActiveSessionCall {
    fn drop(&mut self) {
        if !self.registered {
            return;
        }
        ACTIVE_SESSION_KERNELS.with(|active| {
            let mut active = active.borrow_mut();
            let index = active
                .iter()
                .rposition(|identity| *identity == self.identity)
                .expect("active session call is registered");
            active.remove(index);
        });
    }
}

struct KernelExecutionGuard {
    identity: usize,
}

impl ProcessExecutionGuard for KernelExecutionGuard {
    fn enter(&self) -> Result<Box<dyn Any>, phenix_graph::Failure> {
        Ok(Box::new(ActiveSessionCall::inherit(self.identity)))
    }
}

/// One running network, built from a fixed set of plugins.
pub struct Kernel {
    // The session mutex protects ownership transfer only. Plugin callbacks run
    // with the session leased out of the mutex.
    session: ExclusiveSlot<NetworkSession>,
    session_identity: usize,
    compiled: CompiledNetwork,
    artifacts: BTreeMap<Key, CandidateArtifacts>,
    _leases: Vec<ContributionHandle<RegisteredContribution>>,
    // Keep definition/offer/consumer code alive after session and factory teardown.
    plugins: Vec<PluginSnapshot>,
    code_lease: Arc<dyn Send + Sync>,
}

impl Kernel {
    /// Immutable declaration inspection never admits work or exposes process state.
    pub fn compiled(&self) -> &CompiledNetwork {
        &self.compiled
    }

    /// The plugins this kernel was built from.
    pub fn plugins(&self) -> &[PluginSnapshot] {
        &self.plugins
    }

    /// Retain the same execution code ownership used by jobs and native packets,
    /// including on independently escapable cleanup failures. Call before cloning
    /// any handle that will escape this Kernel; earlier clones are not enriched.
    pub fn lease_failure(&self, failure: phenix_graph::Failure) -> phenix_graph::Failure {
        failure.with_lease(self.code_lease.clone())
    }

    /// Retrieve this candidate's composed export, never a shared snapshot slot.
    /// Missing keys and mismatched types return None.
    pub fn export<T: Send + Sync + 'static>(&self, key: &Key) -> Option<&T> {
        self.artifacts.get(key)?.export.as_ref()?.downcast_ref()
    }

    fn lease_session(&self) -> Option<SessionLease<'_>> {
        self.session.try_take().map(|lease| SessionLease {
            lease,
            notify_on_drop: false,
        })
    }

    /// Run an exclusive session operation without holding the kernel mutex.
    /// Same-thread re-entry through this Kernel returns an error instead of waiting
    /// on its own session lease. All concurrent callers also fail fast, so a
    /// plugin holding another mutex cannot wait behind a callback needing it.
    pub fn with_session<R>(
        &self,
        use_session: impl FnOnce(&mut NetworkSession) -> R,
    ) -> Result<R, SessionAccessError> {
        let _active = ActiveSessionCall::enter(self.session_identity)
            .map_err(|()| SessionAccessError::Reentrant)?;
        let mut session = self.lease_session().ok_or(SessionAccessError::Busy)?;
        session.notify_on_drop();
        let result = use_session(&mut session);
        Ok(result)
    }

    /// Convert before acquiring session ownership, then use raw admission.
    /// Codec callbacks may panic, block or reenter; no rollback is implied.
    /// Errors, including WouldBlock/Reentrant, return the constructed Value.
    pub fn inject_key<T: Send + Sync + 'static>(
        &self,
        key: phenix_graph::InputKey<T>,
        payload: T,
    ) -> Result<(), InjectionError> {
        let value = key.value(payload);
        self.inject(key.name(), value)
    }

    /// Inject one value. Reentrant same-thread session access returns the value
    /// with `ConnectionError::Reentrant`.
    pub fn inject(&self, input: &str, value: Value) -> Result<(), InjectionError> {
        let _active = match ActiveSessionCall::enter(self.session_identity) {
            Ok(active) => active,
            Err(()) => {
                return Err(InjectionError {
                    reason: phenix_graph::connection::ConnectionError::Reentrant,
                    value,
                });
            }
        };
        let Some(mut session) = self.lease_session() else {
            return Err(InjectionError {
                reason: phenix_graph::connection::ConnectionError::WouldBlock,
                value,
            });
        };
        let result = session.inject(input, value);
        if result.is_ok() {
            session.notify_on_drop();
        }
        result
    }

    /// Drive a session budget with no kernel mutex held across dispatcher/process
    /// callbacks. Same-thread re-entry through this Kernel fails fast.
    pub fn run_steps(&self, budget: usize) -> Result<RunReport, SessionAccessError> {
        let _active = ActiveSessionCall::enter(self.session_identity)
            .map_err(|()| SessionAccessError::Reentrant)?;
        let mut session = self.lease_session().ok_or(SessionAccessError::Busy)?;
        Ok(session.run_until_idle(budget))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phenix_graph::process::LocalProcessDispatcher;
    use std::sync::Mutex;

    #[test]
    fn recursive_session_calls_fail_fast_without_discarding_input_ownership() {
        let kernel =
            Kernel::build("session-reentrancy", [], Arc::new(LocalProcessDispatcher)).unwrap();
        let independent =
            Kernel::build("independent-session", [], Arc::new(LocalProcessDispatcher)).unwrap();

        kernel
            .with_session(|_| {
                assert_eq!(
                    kernel.with_session(|_| ()).unwrap_err(),
                    SessionAccessError::Reentrant
                );
                assert_eq!(
                    kernel.run_steps(1).unwrap_err(),
                    SessionAccessError::Reentrant
                );
                let error = kernel.inject("missing", Value::local(71_i64)).unwrap_err();
                assert_eq!(
                    error.reason,
                    phenix_graph::connection::ConnectionError::Reentrant
                );
                assert_eq!(*error.value.borrow::<i64>().unwrap(), 71);
                independent.with_session(|_| ()).unwrap();
            })
            .unwrap();
        // The first scope has left no stale thread-local owner behind.
        kernel.with_session(|_| ()).unwrap();
        assert_eq!(
            kernel
                .inject("missing", Value::local(2_i64))
                .unwrap_err()
                .reason,
            phenix_graph::connection::ConnectionError::InvalidDestination
        );
    }

    #[test]
    fn concurrent_session_calls_fail_fast_without_kernel_lock_inversion() {
        use std::sync::mpsc;
        use std::time::Duration;

        let kernel = Kernel::build("session-lease", [], Arc::new(LocalProcessDispatcher)).unwrap();
        let kernel = Arc::new(kernel);
        let external = Arc::new(Mutex::new(()));
        let callback_kernel = kernel.clone();
        let callback_external = external.clone();
        let (entered_tx, entered_rx) = mpsc::channel();
        let (attempted_tx, attempted_rx) = mpsc::channel();
        let contender_kernel = kernel.clone();
        let contender_external = external.clone();
        let contender = std::thread::spawn(move || {
            entered_rx.recv_timeout(Duration::from_secs(2)).unwrap();
            let _external_lock = contender_external.lock().unwrap();
            let result = contender_kernel.with_session(|_| ());
            attempted_tx.send(result).unwrap();
        });

        callback_kernel
            .with_session(|_| {
                assert!(callback_kernel.session.lock_is_available());
                entered_tx.send(()).unwrap();
                assert_eq!(
                    attempted_rx.recv_timeout(Duration::from_secs(2)).unwrap(),
                    Err(SessionAccessError::Busy)
                );
                // The contender has released its external lock after its
                // nonblocking session attempt, so this acquisition is safe.
                drop(callback_external.lock().unwrap());
            })
            .unwrap();
        contender.join().unwrap();
        assert!(callback_kernel.run_steps(0).is_ok());
    }

    #[test]
    fn panicking_session_callback_restores_lease_and_reentrancy_scope() {
        let kernel = Kernel::build(
            "session-callback-panic",
            [],
            Arc::new(LocalProcessDispatcher),
        )
        .unwrap();

        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            kernel
                .with_session(|_| panic!("session callback panic"))
                .unwrap();
        }));
        assert!(panic.is_err());
        assert!(kernel.session.try_take().is_some());
        assert!(kernel.with_session(|_| ()).is_ok());
    }

    #[test]
    fn same_thread_session_reentry_fails_fast_and_preserves_rejected_input() {
        let kernel = Kernel::build(
            "session-reentry",
            [],
            Arc::new(phenix_graph::process::LocalProcessDispatcher),
        )
        .unwrap();
        let kernel = Arc::new(kernel);

        let nested = kernel
            .with_session(|_| {
                assert!(kernel.session.lock_is_available());
                kernel.run_steps(1)
            })
            .unwrap()
            .unwrap_err();
        assert_eq!(nested, SessionAccessError::Reentrant);
        let error = kernel
            .with_session(|_| kernel.inject("input", Value::local(41_i64)))
            .unwrap()
            .unwrap_err();
        assert_eq!(
            error.reason,
            phenix_graph::connection::ConnectionError::Reentrant
        );
        assert_eq!(error.value.borrow::<i64>(), Some(&41));
    }

    #[test]
    fn panicking_session_callback_restores_exclusive_ownership() {
        let kernel = Kernel::build(
            "session-panic",
            [],
            Arc::new(phenix_graph::process::LocalProcessDispatcher),
        )
        .unwrap();

        let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            kernel
                .with_session(|_| panic!("session callback panic"))
                .unwrap();
        }));
        assert!(panic.is_err());
        assert!(kernel.session.try_take().is_some());
        assert!(kernel.run_steps(0).is_ok());
    }

    #[test]
    fn session_release_notifies_after_restore_on_success_and_unwind() {
        let mut kernel =
            Kernel::build("session-notify", [], Arc::new(LocalProcessDispatcher)).unwrap();
        // An empty network has completed, so nothing would wake its listener.
        let mut builder = NetworkBuilder::new();
        let sink = builder
            .add(
                "sink",
                Arc::new(phenix_graph::ComponentDef::sink(|_: &i64| {})),
            )
            .unwrap();
        let capacity = std::num::NonZeroUsize::MIN;
        builder
            .expose_input("in", sink.input::<i64>("input").unwrap(), capacity)
            .unwrap();
        kernel.session = ExclusiveSlot::new(builder.build().unwrap().compile().unwrap().start());
        let mut listener = kernel.with_session(|s| s.wake_listener()).unwrap();
        assert!(listener.wait_timeout(std::time::Duration::ZERO));
        for unwind in [false, true] {
            assert!(!listener.wait_timeout(std::time::Duration::ZERO));
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                kernel
                    .with_session(|_| {
                        assert_eq!(
                            kernel.with_session(|_| ()),
                            Err(SessionAccessError::Reentrant)
                        );
                        if unwind {
                            panic!("session callback unwind");
                        }
                    })
                    .unwrap();
            }));
            assert_eq!(result.is_err(), unwind);
            assert!(listener.wait_timeout(std::time::Duration::ZERO));
            assert!(kernel.session.try_take().is_some());
            assert!(ActiveSessionCall::enter(kernel.session_identity).is_ok());
        }
    }
}
