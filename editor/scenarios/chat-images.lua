-- Attached pictures stand above the text that refers to them, in the prompt and
-- in the transcript. The pictures themselves need a terminal that draws them,
-- see docs/mcp.md.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

return scenario("send two pictures", {
  chat.start,
  lua([[
    local file = assert(io.open("dot.png", "wb"))
    file:write(vim.base64.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="))
    file:close()
    assert(vim.uv.fs_copyfile("dot.png", "second.png"))
  ]]),
  keys("<Esc>:Phenix image dot.png<CR>"),
  wait_for("[image 1] dot.png"),
  keys(":Phenix image second.png<CR>"),
  wait_for("[image 1] dot.png  [image 2] second.png"),
  keys("A"),
  input("What do they show?"),
  -- The prompt stays as typed, also outside of insert mode.
  keys("<Esc>"),
  expect("[image 1] [image 2] What do they show?"),
  look(),
  keys("<CR>"),
  wait_for("I see 2 pictures."),
  expect("[image 1] [image 2] What do they show?"),
  expect("[image 1] dot.png"),
  expect("[image 2] second.png"),
  look(),
}, chat.open)
