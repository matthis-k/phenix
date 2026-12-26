# Launcher intent regression cases

- `cases.json` is the accumulated compatibility replay. Keep the existing queries and append new ones rather than replacing them.
- `agreed-cases.json` is the executable record of choices made in launcher design reviews. Its stable IDs refer to the questionnaire (Q) or follow-up (C). Append scenarios under new IDs, including spelling, Space/Backspace, ambiguity, and provider-scope variants. Deliberately keep both old and new fixtures when they distinguish the conditions.
- If a new intended result conflicts with an existing agreed case, surface the two concrete inputs, their fixture conditions, and the behavior that changes. Do not remove, skip, weaken, or rewrite an expectation without agreement. Exploratory cases belong in the compatibility replay until their intended behavior is agreed.
- The intent suite runs the production policy engine. For cases concerning execution, also use the offscreen typing suite and a mock activation port; a visible row alone does not establish what Enter will do.

From `configs/phenix-shell`:

```sh
bash plugins/launcher/tests/run-intent-audit.sh
bash plugins/launcher/tests/run-wifi-connect-tests.sh
python3 plugins/launcher/tests/typing/run-typing-offscreen.py .
```


`pending-migration-cases.json` preserves the 15 follow-up questionnaire scenarios
for Screenshot, Audio, Power, Files, Web and Calculator. The `verifiedBy`
entries point to their executable assertions. The file lookup cases use
synthetic completion and the action cases use recorders; do not treat them
as live compositor, filesystem or device verification. Keep the earlier
`agreed-cases.json` fixtures append-only.
