-- Above the prompt: the model, who bills it, how much is left and what goes
-- along. Above the transcript: what the session does.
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
  choose_model(),
  wait_for("glm-5.3-flash · OpenCode Go"),
  wait_for("▰▰▰▰▰▰▰▰▰▱ month 89% left"),
  expect("● ready"),
  look(),

  -- What goes along with the next message stands next to it.
  chat.ask("How should sessions run?"),
  wait_for("I would take the second one."),
  keys("<C-w>kgg/They share<CR><CR>", { interval_ms = 50 }),
  wait_for("1 reference"),
  look(),

  -- The popup with every limit shows whole lines in a narrow editor too.
  resize(100, 30),
  keys("<Esc>:Phenix usage<CR>"),
  wait_for("month: 89% left, resets"),
  expect("5h: 95% left, resets"),
  expect("Last tokens: 12345 input, 678 output"),
  look(),
  resize(150, 40),

  -- Another chat, when little is left.
  keys("<Esc>"),
  click("+ "),
  wait_for("2 new chat"),
  choose_model(),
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
