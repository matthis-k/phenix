-- The work of agents is one line that counts them. It opens to their messages and
-- leads to the chat of each agent.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

---Put the cursor on the line with this text and press the keys.
local function on(text, key)
  return { keys(("/%s<CR>"):format(vim.fn.escape(text, "/")), { interval_ms = 20 }), keys(key) }
end

return scenario("follow agents in the conversation", {
  chat.start,
  chat.ask("Please split this"),
  wait_for("I thanked write-tests."),
  expect("I started two sessions."),
  expect("▸ Subagents  2 done · 2 total"),
  expect_no("review-parser."),
  expect_no("Report from agent"),
  look(),
  keys("<C-w>k"),
  on("▸ Subagents", "<CR>"),
  wait_for("▸ + review-parser  Please do this: review-parser."),
  expect("● write-tests  done"),
  expect("▸ review-parser  Done: review-parser."),
  expect("▸ → review-parser  Thank you, that helps."),
  expect("▸ Assistant  I thanked review-parser."),
  look(),
  on("→ review-parser", "<CR>"),
  wait_for("I will tell the user:"),
  expect("2. what is still open"),
  expect("gd opens the chat"),
  look(),
  on("▸ write-tests", "gd"),
  wait_for("From orchestrator"),
  expect("Done: write-tests."),
  look(),
}, chat.open)
