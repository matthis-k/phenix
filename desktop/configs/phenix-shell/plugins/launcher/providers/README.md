# Launcher provider contract, v1 (review)

This is the first migration slice. A launcher instance can enable explicitly
scoped providers without patching the shell's list of built-ins or registering
any of the old scoring policies. Unscoped search and built-in providers still
use the legacy ranker; Calculator, Desktop Entries, and the first system
actions now generate v1 candidates.

## Add a provider

Bind the launcher instance's `providerExtensions` property to registrations.
Only a trusted consumer configuration sets handlers. For example, with
`ProjectsProvider.qml` instantiated as `projectsProvider`:

```qml
providerExtensions: [{
    provider: projectsProvider,
    enabled: true,
    handlers: {
        open: projectId => projectCommands.openCurrentProject(projectId),
        terminal: projectId => projectCommands.openProjectTerminal(projectId),
        "copy-path": projectId => projectCommands.copyProjectPath(projectId)
    }
}]
```

Handler methods return true on success and should resolve current, authorized
targets by ID. They own domain validation. They are **not** arbitrary commands
from the provider and should not evaluate target strings as shell code.
No Projects extension or filesystem permissions are enabled by default.

A provider supplies `version: 1`, a unique `providerId`, one literal scope such
as `@project`, and one of these sources:

* `nodes`: data-only catalog. Title-token matching is the default.
* `search(request) -> Node[]`: trusted QML or JS. Request provides original
  `raw`, normalized scope-free `text`, `tokens`, and trailing-space `browse`.
* `searchAsync(request, publish) -> cancel()`: optional one-shot asynchronous
  form. Call `publish({nodes: [...]})` once. The host rejects obsolete replies.
  The timer is bounded; it cannot preempt synchronous in-process QML code.

Duplicate scopes, duplicate provider IDs and unsupported versions do not run.
Registered extension scopes cannot override a built-in reserved scope.

## Nodes and actions

Each node has a stable local `id`, a `title`, and optional `subtitle`, `icon`,
`children` and `browseOnly`. IDs are unique throughout that provider's tree. Node IDs may include ASCII
letters, digits, dot, colon, percent, underscore, and hyphen so adapters can
keep the original identity of case-sensitive installed entries and actions.
An action is `{verb, target, label?}`; its verb needs an explicitly granted
host handler. For alternates, declare `actions: [{id, verb, target, label?}]`
and set `defaultAction` to an action ID. Without a granted declared default,
Enter does nothing; other choices remain explicit. Omit actions or use `kind: "heading"` for non-selectable
groups. `kind: "delegate"` and `defaultChild: id` let a group deliberately
use a direct child's action. `explicitSelection` disables the default.

Optional evidence is `[{token: 0, quality: "exact" | "prefix" | "fuzzy"}]`.
The host requires coverage, uses the weakest covered token, determines ties
before clamping visible rows, and doesn't default fuzzy-only or bare-scope
results. The provided `fieldEvidence` helper is a starting point for reusable
matchers. Do not equate this first reducer with the existing path ranker.

Rows are Phenix-owned. A provider cannot inject recipes, key handlers, QML,
service payloads or confirmation rules. Shared Enter and pointer command paths
look up the action in the current snapshot before dispatch.

## Contribute to an existing provider

An owner declares a named point, e.g. `contributionPoints: ["project.actions"]`,
and adds `contributionPoint` and `contributionTarget` on eligible nodes. A
trusted launcher configuration can attach a data-only pack to that owner's
registration, for example:

```js
contributions: [{
    id: "editor", owner: "example.projects", version: 1, point: "project.actions",
    actions: [{ id: "edit", title: "Open in Editor", verb: "open-editor" }]
}]
```

The owner supplies the target, the launcher must separately grant the verb, and
the contributing package can only append namespaced children. It cannot change
the owner’s default, scope, matching or existing children. The registration is
an explicit dependency on the owner's ID and contract version.

## External process

`ProcessProvider.qml` accepts a trusted argv prefix (prefer an absolute
executable path). It appends **one JSON argv element**, e.g.
`{"version":1,"query":"atlas","browse":false}`; no shell intermediary.
The worker writes one newline-terminated JSON object to stdout and exits zero:

```json
{"version":1,"nodes":[{"id":"atlas","title":"Atlas","action":{"verb":"open","target":"atlas"}}]}
```

Keep sensitive text out of this transport: query argv can be visible to local
process inspection. Enable only deliberately installed commands; a separate
process is not a sandbox. The worker has a timeout and the response line is
rejected above 65,536 characters. Output is a snapshot, not streaming deltas.
The in-process adapter and async lifecycle have offscreen integration coverage;
the Quickshell subprocess adapter needs a packaged runtime smoke test.

## Next migration steps

1. Calculator now produces v1 candidates. The temporary compatibility adapter
   keeps the existing built-in route and row IDs while the v1 tests exercise
   the same provider directly. The old score registry is still used for
   recognition across built-ins.
2. Desktop Entries now use the v1 candidate tree with a temporary legacy
   rank/row adapter. Their provider owns action grouping and live Desktop Entry
   target validation.
3. System Actions now emit typed candidates for screenshots, Audio and
   Notifications navigation, explicit brightness, application-wide mute, and
   guarded shutdown. Wi-Fi, VPN, Bluetooth, and other system aliases still
   use their existing backend strategies. Guarded shutdown remains on the
   first-party confirmation route and is not exposed to v1 extension dispatch.
4. Files and Web use typed query intents. The cross-provider arbiter handles
   explicit Web cues, direct web addresses, and app/file ties before display
   limits. An exact app title submits a narrow, local collision check to the
   Files provider; explicit file scopes remain independent. Third-party
   extensions are still opt-in and explicitly scoped in v1.
5. Add value controls or trusted previews once a second real consumer needs
   each. They are not promised by this v1 API.

Run the fixture with `node --test plugins/launcher/tests/provider-contract.cjs` and
the real launcher controller entry point with
`python3 plugins/launcher/tests/typing/run-typing-offscreen.py .`.
