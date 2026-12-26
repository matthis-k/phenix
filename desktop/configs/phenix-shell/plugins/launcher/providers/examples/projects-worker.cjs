// Standalone protocol example, invoked as: node projects-worker.cjs REQUEST_JSON
const request = JSON.parse(process.argv[2] || "{}");
if (request.version !== 1 || typeof request.query !== "string" || typeof request.browse !== "boolean")
  process.exitCode = 2;
else {
  const { fieldEvidence } = require("../ProviderContract.js");
  const tokens = request.query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const title = "Atlas";
  process.stdout.write(JSON.stringify({
    version: 1,
    nodes: [{ id: "atlas", title, icon: "folder-symbolic",
      evidence: fieldEvidence(tokens, title), action: { verb: "open", target: "atlas" } }]
  }) + "\n");
}
