-- Above the prompt: the model, who bills it and how much is left. Above the
-- transcript: what the session does.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

local function choose_model()
  return {
    keys("<Esc>:Phenix model<CR>"),
    wait_for({ type = "window", filetype = "phenix-tree", current = true }),
    wait_for({ type = "text", text = "OpenCode Go ", window = 0 }),
    keys("/glm<CR>", { interval_ms = 100 }),
    wait_for_no({ type = "window", filetype = "phenix-tree" }),
  }
end

return scenario("see how much usage is left", {
  chat.start_with_plan,
  -- The model is chosen before there is a session, and stays with the draft.
  choose_model(),
  wait_for("glm-5.3-flash · OpenCode Go"),
  -- What is left belongs to the account, so it is known before any prompt.
  wait_for("▰▱▱▱▱▱▱▱▱▱ month 12% left"),
  expect("1 new chat"),
  look(),

  -- The list of accounts says it too, with every limit in one line inside.
  keys("<Esc>:Phenix auth<CR>"),
  wait_for({ type = "text", text = "month 12% left", window = 0 }),
  look({ window = 0 }),
  keys("gg<CR>", { interval_ms = 100 }),
  wait_for({ type = "text", text = "month 12% · 5h 95% left", window = 0 }),
  expect({ type = "text", text = "glm-5.3-flash", window = 0 }),
  look({ window = 0 }),
  keys("q"),
  wait_for_no({ type = "window", filetype = "phenix-tree" }),

  -- The bar stays above what the next message refers to.
  chat.ask("How should sessions run?"),
  wait_for("I would take the second one."),
  expect("month 12% left"),
  expect("● ready"),
  keys("<C-w>kgg/They share<CR><CR>", { interval_ms = 50 }),
  wait_for("[1] “"),
  look(),

  -- The popup with every limit shows whole lines in a narrow editor too.
  resize(100, 30),
  keys("<Esc>:Phenix usage<CR>"),
  wait_for("month: 12% left, resets"),
  expect("5h: 95% left, resets"),
  expect("Last tokens: 12345 input, 678 output"),
  look(),
  resize(150, 40),

  -- Another chat goes on with the same model and account and asks nothing.
  keys("<Esc>"),
  click("+ "),
  wait_for("2 new chat"),
  expect("glm-5.3-flash · OpenCode Go"),
  -- The popup from before covers this corner for a moment.
  wait_for("▰▱▱▱▱▱▱▱▱▱ month 12% left"),
  chat.ask("And in short?"),
  expect_no({ type = "window", filetype = "phenix-tree" }),
  look(),

  -- At the limit the line above the prompt says why nothing goes on.
  chat.ask("Rewrite the whole repository"),
  wait_for("month limit reached · resets"),
  wait_for("× blocked"),
  -- Popups cover this corner again.
  wait_for("▱▱▱▱▱▱▱▱▱▱ month 0% left"),
  look(),
}, chat.open)
