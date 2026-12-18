# Code quality for Rust and Qt QML

Can a maintainer find the decision, predict its effects and change it without
also editing unrelated code? Review the parts that apply to the change.
Respect the owning repository’s contracts. A nearby implementation can have
the same problem you are fixing.

A change to the shared edge indicator belongs in `Phenix.Ui`. Changing which
panel opens in Canvas should leave Shell alone. Use a similar follow-up edit
to compare two working designs.

## Shared

- **S1 · Give each rule one owner.** Share the decision that must stay consistent. Let callers choose independent behavior. If this policy changes tomorrow, which separate implementations must a maintainer remember to update together?
- **S2 · Keep dependencies pointed at the owner.** Expose a small contract. Keep product policy and protocol details out of shared foundations. Could a second consumer use the shared module without importing the first consumer’s product types or setup?
- **S3 · Make each abstraction earn its place.** Add an abstraction when it names a concept, protects a rule, isolates a dependency or enables an actual extension. Remove the layer mentally. Which guarantee, independent change or piece of clarity disappears?
- **S4 · Make the main path easy to read.** Name domain decisions and units. Keep the normal path visible and explain surprising constraints where they matter. Can another reader predict the result, failure path and state changes without repeatedly jumping between definitions?
- **S5 · Make side effects and lifetime explicit.** Separate deciding what to do from committing it. Give transient state, cancellation and cleanup a clear owner. What remains after cancellation, retry or a late result? Can a reader locate the single point at which the change becomes durable?
- **S6 · Retire superseded paths.** When replacing behavior, migrate its callers and remove obsolete branches, aliases and parallel state within scope. Can a caller still reach the old implementation? If both paths must live, which consumer needs the old one and when can it go?
- **S7 · Make contracts readable in code and tests.** State the observable promise. Use small examples and tests that survive a valid internal refactor. If an internal helper were renamed or storage reorganized, which tests would need to change, and why?

## Rust

- **R1 · Encode meaningful distinctions in types.** Use newtypes for easily confused values, enums for exclusive states and checked construction for constrained values. Which invalid calls or states can the compiler reject? Which values still need validation at the input boundary?
- **R2 · Choose the simplest form of dispatch.** Use a function for one operation, an enum for a closed choice and a small trait for behavior that others can extend. Can a new plugin implement its behavior without adding a product-specific arm to a central match?
- **R3 · Let ownership follow use.** Borrow for temporary access, take ownership for transfer, and introduce shared ownership only when lifetimes require it. For a new `clone()`, `Rc` or `Arc`, what must outlive the call or be shared? What is the actual cost of this operation?
- **R4 · Keep the public API intentional.** Use the narrowest useful visibility. Expose domain operations and document caller obligations, errors and surprising costs. Can a caller use the API correctly from the signature and its docs? Which new public items constrain future changes?
- **R5 · Preserve useful failure information.** Use `Option` for normal absence and `Result` for failure. Preserve actionable causes until the layer that decides recovery. Can the caller distinguish missing data, invalid input and a failing dependency when those require different actions?
- **R6 · Keep control flow direct.** Use iterators for clear transformations, loops for stateful steps and exhaustive matches when each case matters. Can a reader locate mutation, early exits and allocations without simulating a long chain of closures?
- **R7 · Make suspension points safe to reason about.** Release blocking locks before `.await` or a reentrant callback. Define what cancellation leaves behind. At each suspension, what is still borrowed or locked? Can a dropped task leave partial state, lose an event or publish a stale result?
- **R8 · Isolate unsafe operations and foreign calls.** Keep unsafe operations small. State their exact preconditions and explain locally why each one holds. Can a safe caller violate a hidden assumption about validity, aliasing, length, threads or lifetime? Who releases each foreign resource?
- **R9 · Use lints to explain exceptions.** Follow the project’s Rust formatting and Clippy settings. Keep exceptions narrow and give the reason. Does a suppression identify a real tradeoff at the smallest applicable scope? Would it hide a different future finding?

## Qt QML

- **Q1 · Declare what a component needs.** Use typed `required property` inputs for mandatory data, sensible defaults for optional values and explicit signals for user intent. Can the component be created in a second host using only its public inputs, imports and documented dependencies?
- **Q2 · Keep derived properties bound.** Use side-effect-free bindings for values that follow other state. Use handlers to request actions or update genuinely local state. After the first click and a later model update, is the binding still live? Is there a second handler writing the same derived property?
- **Q3 · Give geometry one owner per axis.** Let a parent layout size its managed children using implicit sizes and `Layout.*` hints. Keep anchors out of that competition. Which object sets the final position and size on each axis? Does it still work with longer labels and a narrower parent?
- **Q4 · Keep durable state out of delegates.** Store persistent row state in a model or view owner keyed by stable identity. Treat a delegate as disposable. After scrolling, reuse, reordering or model replacement, can the wrong row inherit selection, an edit or a timer?
- **Q5 · Reuse controls before rebuilding them.** Start with Qt Quick Controls and the Phenix style. Put a recurring interaction in `Phenix.Ui` and leave host actions with the host. Could this control use the shared style and still expose the right focus, accessible name, activation and interaction behavior?
- **Q6 · Keep expensive work away from live bindings.** Keep presentation logic local. Move repeated heavy computation, I/O and durable domain decisions behind an appropriate model or service. What runs per pointer sample or per visible delegate? Which binding or model change triggers it, and how much work is repeated?

## Rust and QML together

- **B1 · Separate user intent from authoritative state.** Let QML request a change, let the domain owner decide it and expose the resulting state through a narrow Qt interface. If a command is rejected, cancelled or triggered by a shortcut, does the view converge on the same state without a second copy of the rule?
- **B2 · Publish coherent updates with a clear lifetime.** Translate types once at the adapter. Notify on real changes and deliver model operations on the model’s owning thread. Trace one update across the boundary. Which ID, units, failure and lifetime cross it? Can late work update a closed or replaced document?

## Reading the report

Use the [shared reporter](https://github.com/matthis-k/phenix-flake-ci/issues/81) to locate review candidates. The report can identify a dependency declaration or a missing safety note. It cannot prove a design sound, decide when two policies should be shared or rank repositories. Keep the following judgments separate.

- Ask a reader to explain a normal case and a failure before running the code. Record accuracy separately from time.
- Count independent decision points that must change together. Distinguish production edits from tests, deployment wiring and regenerated files.
- Check what a new public type, input or dependency requires of a caller. A type that prevents invalid calls may justify more code.
- Look for tests broken by an internal refactor that preserved the public contract.
- Treat length, complexity, clone matches and lint totals as leads. Require a concrete example before recommending a rewrite.

## Evidence and limits

Studies of comprehension and coupling motivate the review questions. They do not establish numerical thresholds for these repositories. The language choices follow Rust and Qt guidance. The ownership examples follow [Phenix responsibilities](../CONTRIBUTING.md#find-the-owner).

- **Research**  [Comprehension](https://arxiv.org/abs/2007.12520) · [Prediction limits](https://www.sciencedirect.com/science/article/pii/S0164121222002370) · [Architecture](https://research.google/pubs/understanding-architectural-complexity-maintenance-burden-and-developer-sentiment-a-large-scale-study/) · [Duplication](https://arxiv.org/abs/1701.05472) · [Exceptions](https://plg.uwaterloo.ca/~migod/846/papers/fse06-kim.pdf#page=1)
- **Rust**  [API Guidelines](https://rust-lang.github.io/api-guidelines/checklist.html) · [Traits](https://doc.rust-lang.org/book/ch18-02-trait-objects.html) · [Panics](https://doc.rust-lang.org/book/ch09-03-to-panic-or-not-to-panic.html) · [Clippy](https://doc.rust-lang.org/stable/clippy/lints.html) · [Safety comments](https://std-dev-guide.rust-lang.org/policy/safety-comments.html)
- **Qt**  [Conventions](https://doc.qt.io/qt-6.8/qml-codingconventions.html) · [Bindings](https://doc.qt.io/qt-6.8/qtqml-syntax-propertybinding.html) · [Layouts](https://doc.qt.io/qt-6.8/qtquicklayouts-overview.html) · [Delegates](https://doc.qt.io/qt-6.8/qml-qtquick-listview.html) · [Model updates](https://doc.qt.io/qt-6.8/qabstractitemmodel.html)
