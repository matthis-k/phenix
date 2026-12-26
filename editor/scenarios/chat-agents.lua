-- What agents do is one line of the conversation, and it leads to their chats.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

---Put the cursor on the line with this text and press the keys.
local function on(text, key)
  return { keys(("/%s<CR>"):format(vim.fn.escape(text, "/")), { interval_ms = 20 }), keys(key) }
end

return scenario("follow agents without losing the conversation", {
  chat.start,
  chat.ask("Please split this"),
  wait_for("I thanked write-tests."),
  expect("2 subagents"),
  expect("6 messages"),
  -- Neither the calls nor the reports are in the conversation.
  expect_no("Report from agent"),
  expect_no("Thank you, that helps."),
  look(),
  keys("<C-w>k"),
  on("2 subagents", "<CR>"),
  wait_for("→ review-parser  Thank you, that helps."),
  expect("← review-parser  Done: review-parser."),
  on("→ review-parser", "<CR>"),
  wait_for("I will tell the user:"),
  expect_no("→ review-parser  Thank you"),
  expect("2. what is still open"),
  look(),
  on("● write-tests", "<CR>"),
  wait_for("From orchestrator"),
  expect("Done: write-tests."),
  look(),
}, chat.open)
