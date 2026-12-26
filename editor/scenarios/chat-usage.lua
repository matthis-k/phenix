-- Above the prompt: the model, who bills it and how much is left. Above the
-- transcript: what the session does.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

local function choose_model()
  return {
    keys("<Esc>:Phenix model<CR>"),
    wait_for({ type = "window", filetype = "phenix-tree", current = true }),
    wait_for({ type = "text", text = "OpenCode Go/", window = 0 }),
    keys("/glm<CR>", { interval_ms = 100 }),
    wait_for_no({ type = "window", filetype = "phenix-tree" }),
  }
end

return scenario("see how much usage is left", {
  chat.start_with_plan,
  -- The model is chosen before there is a session, and stays with the draft.
  choose_model(),
  wait_for("glm-5.3-flash · OpenCode Go"),
  expect("1 new chat"),
  look(),

  -- The bar stays above what the next message refers to.
  chat.ask("How should sessions run?"),
  wait_for("I would take the second one."),
  wait_for("▰▰▰▰▰▰▰▰▰▱ month 89% left"),
  expect("● ready"),
  keys("<C-w>kgg/They share<CR><CR>", { interval_ms = 50 }),
  wait_for("[1] “"),
  look(),

  -- The popup with every limit shows whole lines in a narrow editor too.
  resize(100, 30),
  keys("<Esc>:Phenix usage<CR>"),
  wait_for("month: 89% left, resets"),
  expect("5h: 95% left, resets"),
  expect("Last tokens: 12345 input, 678 output"),
  look(),
  resize(150, 40),

  -- Another chat goes on with the same model and asks nothing.
  keys("<Esc>"),
  click("+ "),
  wait_for("2 new chat"),
  expect("glm-5.3-flash · OpenCode Go"),
  chat.ask("And in short?"),
  expect_no({ type = "window", filetype = "phenix-tree" }),
  wait_for("▰▱▱▱▱▱▱▱▱▱ month 12% left"),
  look(),

  -- At the limit the line above the prompt says why nothing goes on.
  chat.ask("Rewrite the whole repository"),
  wait_for("month limit reached · resets"),
  wait_for("× blocked"),
  -- Popups cover this corner for a moment.
  wait_for("▱▱▱▱▱▱▱▱▱▱ month 0% left"),
  look(),
}, chat.open)
