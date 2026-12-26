-- Agents take part in the conversation, one line for each message. The line opens
-- and leads to the chat of the agent.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

---Put the cursor on the line with this text and press the keys.
local function on(text, key)
  return { keys(("/%s<CR>"):format(vim.fn.escape(text, "/")), { interval_ms = 20 }), keys(key) }
end

return scenario("follow agents in the conversation", {
  chat.start,
  chat.ask("Please split this"),
  wait_for("I thanked write-tests."),
  -- Each message is a line where it was said.
  expect("▸ + review-parser  Please do this: review-parser."),
  expect("▸ review-parser  Done: review-parser."),
  expect("▸ → review-parser  Thank you, that helps."),
  expect_no("Report from agent"),
  expect_no("I will tell the user:"),
  expect_no("2 subagents"),
  look(),
  keys("<C-w>k"),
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
