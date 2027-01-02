-- How much a model thinks: in the list of models, for a running chat and for the chat of
-- an agent, whose model this editor did not choose.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

return scenario("choose the effort of a model", {
  chat.start_with_plan,
  keys("<Esc>"),
  -- Without a model there is no effort to choose.
  keys(":Phenix effort<CR>"),
  wait_for("Choose a model first"),

  keys("<Space>pm", { interval_ms = 50 }),
  wait_for({ type = "window", title = "Choose a model" }),
  wait_for({ type = "text", text = "OpenCode Go ", window = 0 }),
  keys("gg<CR>", { interval_ms = 50 }),
  wait_for({ type = "window", title = "/ OpenCode Go" }),
  wait_for({ type = "text", text = "GLM 5.3-Flash", window = 0 }),
  keys("G"),
  -- hjkl goes through providers, models and efforts. Only Enter accepts.
  expect({ type = "text", text = "effort ›", window = 0 }),
  keys("l"),
  wait_for({ type = "window", title = "/ OpenCode Go / GLM 5.3-Flash" }),
  expect({ type = "text", text = "✓ default", window = 0 }),
  keys("jl"),
  expect({ type = "window", title = "/ OpenCode Go / GLM 5.3-Flash" }),
  keys("h"),
  wait_for_no({ type = "window", title = "/ GLM 5.3-Flash" }),
  keys("l"),
  wait_for({ type = "window", title = "/ GLM 5.3-Flash" }),
  -- The cursor is still at low.
  look({ window = 0 }),
  keys("<CR>"),
  wait_for("GLM 5.3-Flash, low · OpenCode Go"),
  chat.ask("How much effort?"),
  wait_for("I use low effort."),
  wait_for("● ready"),

  -- The running chat goes on with another effort.
  keys("<Esc><Space>pE", { interval_ms = 50 }),
  wait_for("Effort of OpenCode Go / GLM 5.3-Flash"),
  expect("✓ 2 low"),
  look(),
  keys("<Esc>"),
  wait_for_no("Effort of OpenCode Go"),
  keys(":Phenix effort max<CR>"),
  wait_for("GLM 5.3-Flash, max · OpenCode Go"),
  chat.ask("How much effort now?"),
  wait_for("I use max effort."),
  wait_for("● ready"),
  look(),
  keys("<Esc>:messages clear<CR>:Phenix effort huge<CR>"),
  wait_for("no effort huge"),
  keys("<Esc>:Phenix effort default<CR>"),
  wait_for("GLM 5.3-Flash · OpenCode Go"),

  -- The runtime tells which model an agent uses.
  chat.ask("Please split this."),
  wait_for("I thanked write-tests."),
  lua([[require("phenix_nvim.actions").load_session("s-2")]]),
  wait_for("Done: review-parser."),
  keys("<Esc>:Phenix effort high<CR>"),
  wait_for("GLM 5.3-Flash, high · OpenCode Go"),
  chat.ask("How much effort does it take?"),
  wait_for("I use high effort."),
}, chat.open)
