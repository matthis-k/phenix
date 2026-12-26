-- Tool calls take one line each until they are opened.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

---Put the cursor on the line with this text and press the keys.
local function on(text, key)
  return { keys(("/%s<CR>"):format(vim.fn.escape(text, "/")), { interval_ms = 20 }), keys(key) }
end

return scenario("see what an agent changed and ran", {
  chat.start,
  chat.ask("Fix the parser"),
  wait_for("The test passes."),
  -- What a call did and whether it worked is there without opening it.
  expect("Read tests/parser.lua  2 lines"),
  expect("Edit lua/parser.lua  +2  −1"),
  expect("✗ exit 1"),
  expect_no("Products first"),
  look(),
  keys("<C-w>k"),
  on("Edit lua", "<CR>"),
  wait_for("+  -- Products first."),
  expect("-  return add(text)"),
  on("\\$ tests", "<CR>"),
  -- Output is not Markdown, so its stars stay.
  wait_for("parser *sum* ok"),
  expect("lint: 1 warning"),
  look(),
  keys("3"),
  wait_for("tool: run-command  in local"),
  keys("<CR>"),
  wait_for_no("parser *sum* ok"),
}, chat.open)
