-- The work of agents is one line that says who works. It opens the list of them,
-- and one key shows everything that everyone said and did.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

---Put the cursor on the line with this text and press the keys.
local function on(text, key)
  return { keys(("/%s<CR>"):format(vim.fn.escape(text, "/")), { interval_ms = 20 }), keys(key) }
end

return scenario("follow agents in the conversation", {
  chat.start,
  chat.ask("Work on the parser together"),
  wait_for("I'll start a parser, a tester and a writer."),
  wait_for("▸ Subagents  ◆ tester needs permission · 1 running · 1 done   parser: Read l"),
  expect("◌ 1 agent "),
  expect_no("Find the bug"),
  look(),

  -- What each does. Two of them changed the same file.
  keys("<C-w>k"),
  on("Subagents", "<CR>"),
  wait_for({ type = "window", filetype = "phenix-agents", current = true }),
  expect("◆ tester  needs permission"),
  expect("◌ parser  Read lua/lexer.lua"),
  expect("✓ docs    done"),
  expect("lua/parser.lua  changed by docs, parser"),
  look(),
  -- What waits for the user comes first, where the cursor is.
  keys("x"),
  wait_for("✓ tester  stopped"),

  keys("t"),
  wait_for({ type = "window", filetype = "phenix-timeline", current = true }),
  expect("You          ▸ Work on the parser together"),
  expect("orchestrator ▸ + parser  Find the bug in the parser."),
  expect("docs         ▸ I described it."),
  expect_no("The README has a new part."),
  look(),
  on("I described it", "<CR>"),
  wait_for("The README has a new part."),
  look(),
  keys("f"),
  wait_for("only docs"),
  expect_no("Work on the parser together "),

  -- From there to the chat of the agent, which takes messages like any other.
  keys("gd"),
  wait_for("From orchestrator"),
  expect("Describe the parser."),
  chat.ask("Look at the names too"),
  wait_for("I would take the second one."),
  look(),
  keys("<Esc><Space>pw"),
  wait_for({ type = "window", filetype = "phenix-agents", current = true }),
}, chat.open)
