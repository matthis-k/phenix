-- A completed path in the prompt becomes a file that goes along.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

return scenario("send a file", {
  lua([[
    vim.fn.mkdir("src/deep", "p")
    vim.fn.writefile({ "return 1" }, "src/deep/parser.lua")
    vim.fn.writefile({ "text" }, "src/notes.md")
  ]]),
  chat.start,
  -- Anywhere in the project after an at sign.
  keys("<Esc>i"),
  input("Read @pars"),
  wait_for("src/deep/parser.lua"),
  look(),
  keys("<C-n><CR>", { interval_ms = 100 }),
  wait_for("Read [1](src/deep/parser.lua)"),
  expect("[1] src/deep/parser.lua"),
  -- A path completes without it, with this source and the one for folders.
  input("like src/not"),
  wait_for("src/notes.md"),
  keys("<C-n><CR>", { interval_ms = 100 }),
  wait_for("like [2](src/notes.md)"),
  input("and ./src/no"),
  wait_for("notes.md"),
  keys("<C-n><CR>", { interval_ms = 100 }),
  wait_for("and [3](src/notes.md)"),
  look(),
  -- What is attached stands in a window of its own. Deleting an item there
  -- takes it out of the text.
  expect("Attached 3"),
  keys("<Esc><C-w>kGdd", { interval_ms = 50 }),
  wait_for("Attached 2"),
  expect_no("[3]"),
  keys("u"),
  wait_for("and [3](src/notes.md)"),
  keys("<C-w>j<CR>", { interval_ms = 50 }),
  wait_for_no("Attached"),
  wait_for("I would take the second one."),
  look(),
}, chat.open)
