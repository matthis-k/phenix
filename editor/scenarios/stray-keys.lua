-- Menus and questions in the complete editor, with all its mappings: keys that
-- mean something elsewhere do nothing here, and a question is not answered by
-- what the user was typing when it came.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

local function stray(keys_, filetype)
  return {
    keys(keys_, { interval_ms = 20 }),
    -- What came too late for which-key or a mapping would show by now.
    wait(400),
    expect({ type = "window", filetype = filetype, current = true }),
    expect({ type = "mode", mode = "normal" }),
  }
end

return scenario("press the wrong keys in a menu", {
  chat.start_with_plan,
  keys("<Esc>:messages clear<CR><Space>pm", { interval_ms = 50 }),
  wait_for({ type = "text", text = "OpenCode Go ", window = 0 }),
  -- The leader, other buffers, edits, windows, marks, registers and macros.
  stray("<Space>px", "phenix-tree"),
  stray("<Space>ff", "phenix-tree"),
  stray("HLgl]d", "phenix-tree"),
  stray("ddixoA", "phenix-tree"),
  stray("<C-w>o", "phenix-tree"),
  stray("<C-w>v<C-o>", "phenix-tree"),
  stray("\"ayym1ZZ", "phenix-tree"),
  stray("v<A-j>", "phenix-tree"),
  stray("z", "phenix-tree"),
  expect({ type = "text", text = "OpenCode Go ", window = 0 }),
  look(),
  keys("?"),
  wait_for({ type = "window", title = "Keys", current = true }),
  look(),
  keys("q"),
  wait_for({ type = "window", filetype = "phenix-tree", current = true }),

  -- It follows the size of the editor.
  resize(60, 16),
  expect({ type = "text", text = "Enter choose", window = 0 }),
  look(),
  resize(150, 40),
  keys("/glm", { interval_ms = 30 }),
  wait_for({ type = "text", text = "OpenCode Go/GLM 5.3-Flash", window = 0 }),
  look(),
  keys("<CR>"),
  wait_for("GLM 5.3-Flash · OpenCode Go"),
  lua([[assert(vim.v.errmsg == "", vim.v.errmsg)]]),

  -- The question comes while the next prompt is being written.
  chat.ask("Deploy the service"),
  keys("i"),
  input("and then 1 more thing", { interval_ms = 60 }),
  wait_for({ type = "window", title = "Permission", current = true }),
  expect("and then 1 more thing"),
  look(),
  wait(400),
  keys("1"),
  wait_for("Deployed."),
  -- Writing goes on where it was.
  wait_for({ type = "mode", mode = "insert" }),
  input("!"),
  expect("and then 1 more thing!"),
}, chat.open)
