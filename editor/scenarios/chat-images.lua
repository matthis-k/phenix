-- An attached picture is named in the prompt and in the transcript. The picture
-- itself needs a terminal that draws it, see docs/mcp.md.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

return scenario("send a picture", {
  chat.start,
  lua([[
    local file = assert(io.open("dot.png", "wb"))
    file:write(vim.base64.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=="))
    file:close()
  ]]),
  keys("<Esc>:Phenix image dot.png<CR>"),
  wait_for("[image 1] dot.png · 1 KB"),
  keys("a"),
  input("What is this?"),
  look(),
  keys("<Esc><CR>", { interval_ms = 50 }),
  wait_for("I see 1 picture."),
  expect("[image 1] What is this?"),
  expect("[image 1] PNG · 1 KB"),
  look(),
}, chat.open)
