const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const baseline = fs.readFileSync(process.argv[2], "utf8");
const start = baseline.indexOf("    function looksLikeMath");
const end = baseline.indexOf("    function rootNode", start);
assert.ok(start >= 0 && end > start, "Pass CalculatorBackend.qml from before the migration");
const previous = vm.createContext({ tracer: { trace() {} } });
vm.runInContext(baseline.slice(start, end), previous);
const current = vm.createContext({});
vm.runInContext(fs.readFileSync(path.join(__dirname, "../providers/Arithmetic.js"), "utf8"), current);

let state = 0x7d13cc91;
const draw = n => (state = (Math.imul(state, 1664525) + 1013904223) >>> 0) % n;
const examples = new Set(["2026-12-15", "2+3", "(2*7+)+(1-7)*", "sqrt(3^2", "1.2.3+", "1/0",
  "6", "−3.25 + 9,5", "2 ^ 3 ^ 2", "foo 42", "8 % 3 ^ 2", "2 + )", "(", "-"]);
const atoms = ["0", "1", "3", "7", "-4", "1,5", "0.025", "sqrt(9)", "sin(0)", "(4+5)"];
const operators = ["+", "-", " × ", " ÷ ", "^", "%"];
for (let i = 0; i < 2500; i++) {
  let expr = atoms[draw(atoms.length)];
  for (let j = 0, m = draw(5) + 1; j < m; j++)
    expr += operators[draw(operators.length)] + atoms[draw(atoms.length)];
  if (draw(2)) expr = "(" + expr + ")";
  examples.add(expr);
  const cut = draw(expr.length + 1);
  examples.add(expr.slice(0, cut));
  examples.add(expr.slice(0, cut) + "?" + expr.slice(cut));
}

function outcome(api, text, incomplete) {
  try {
    const raw = api.evaluate(text, incomplete);
    return JSON.stringify(typeof raw === "number" ? { value: api.formatResult(raw) } : raw);
  } catch (error) {
    return "invalid:" + error.message;
  }
}
for (const expr of examples) {
  assert.equal(current.looksLikeMath(expr), previous.looksLikeMath(expr), expr);
  for (const partial of [false, true])
    assert.equal(outcome(current, expr, partial), outcome(previous, expr, partial), expr);
}
console.log(`${examples.size} distinct arithmetic inputs matched old recognition, strict result, and live preview.`);
