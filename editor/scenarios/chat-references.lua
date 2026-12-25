-- `[1]` stands for something that was said, in the prompt and in the transcript.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

return scenario("refer to a part of an answer", {
  chat.start,
  chat.ask("How should sessions run?"),
  wait_for("I would take the second one."),

  -- Enter takes the whole list item and goes back to the prompt.
  keys("<C-w>kgg/They share<CR><CR>", { interval_ms = 50 }),
  wait_for({ type = "mode", mode = "insert" }),
  wait_for("the connections. [1]"),
  expect("[1] “2. One service for all of them. They share the connections.”"),
  input("why?"),
  look(),
  -- On the marker, `gd` goes to the passage.
  keys("<Esc>0gd", { interval_ms = 50 }),
  lua([[assert(vim.api.nvim_get_current_line() == "2. One service for all of them. They share")]]),
  look(),
  keys("<C-w>j<C-w>j$"),

  -- A selection is taken as it is.
  keys("<C-w>k<C-w>k/I would<CR>wve<CR>", { interval_ms = 50 }),
  wait_for("I would [2] take the second one."),
  input("really?"),
  keys("<Esc><CR>", { interval_ms = 50 }),
  wait_for("[1](“2. One service for all…”) why? [2](“would”) really?"),
  wait_for("[2] “would”"),
  look(),

  -- Code gets the next number.
  keys("<C-w>t"),
  wait_for({ type = "window", name = "notes.lua", current = true }),
  keys("<Space>pr"),
  wait_for("[3] notes.lua:1"),
}, chat.open)
