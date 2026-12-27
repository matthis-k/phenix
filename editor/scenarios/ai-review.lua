-- Let a model review a diff: choose the model and its effort, read the findings at
-- their lines, dismiss one and send another one as a comment.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

return scenario("let a model review a diff", {
  lua([[
    local function git(...)
      local result = vim.system({ "git", "-c", "user.name=test", "-c", "user.email=test@localhost", ... }):wait()
      assert(result.code == 0, result.stderr)
    end
    git("init", "--quiet")
    git("add", "--all")
    git("commit", "--quiet", "--message", "first")
  ]]),
  chat.start_with_plan,
  keys("<Esc>"),
  lua([[vim.schedule(function() require("phenix.review").review("some.patch", { ai = false }) end)]]),
  wait_for("<leader>pr lets one review it"),
  keys("<Space>pr", { interval_ms = 50 }),
  wait_for({ type = "window", title = "Choose a model" }),
  keys("<CR>"),
  wait_for({ type = "window", title = "Choose a model / OpenCode Go" }),
  -- Below the model are its levels of effort.
  keys("Gl"),
  wait_for({ type = "window", title = "/ OpenCode Go / GLM 5.3-Flash" }),
  keys("Gk", { interval_ms = 50 }),
  look(),
  keys("<CR>"),
  wait_for("Reviewed by OpenCode Go / GLM 5.3-Flash, high: 3 findings"),
  expect("I read both files, high effort."),
  expect("Callers get a second value  notes.lua:2"),
  -- One about the whole change has its text at the top.
  expect("Nothing checks the new value."),
  expect("`f(g())` passes it on"),
  expect("It names lines that are not there"),
  expect("· 3 findings"),
  look(),
  -- The list leads to the lines.
  keys("gg/second value  notes<CR><CR>"),
  lua([[local row = require("phenix.review").at(vim.api.nvim_get_current_win()).rows[vim.fn.line(".")]
    assert(row.new == 2, vim.inspect(row))]]),

  -- Dismissing one keeps its title, and the same key takes it back.
  keys("gg/No test<CR>x"),
  wait_for("✓ No test · dismissed"),
  expect("· 2 findings"),
  expect_no("Nothing checks the new value."),
  keys("x"),
  wait_for("· 3 findings"),
  keys("x"),

  -- A finding goes to nobody until the user makes a comment of it.
  keys("S"),
  wait_for("Write a comment with c first"),
  keys("G?high  Callers<CR>c"),
  wait_for("Comment"),
  input(" Please fix this."),
  look(),
  keys("<Esc><CR>"),
  wait_for("✓ Callers get a second value · in your comment"),
  expect("1 comment to send"),
  expect("· 1 finding"),
  look(),
  -- Without the comment the finding is open again.
  keys("G?● notes.lua:2<CR>c"),
  wait_for("Comment"),
  keys("<Esc>ggdG<CR>"),
  wait_for("· 2 findings"),
  -- All of it is there the next time.
  keys("q"),
  lua([[vim.schedule(function() require("phenix.review").review("some.patch", { ai = false }) end)]]),
  wait_for("✓ No test · dismissed"),
  expect("· 2 findings"),

  -- An explanation beside it, and a second review replaces the first.
  keys("<Space>pe", { interval_ms = 50 }),
  wait_for({ type = "window", title = "Choose a model / OpenCode Go" }),
  keys("<CR>"),
  wait_for("What it returns"),
  expect("Reviewed by OpenCode Go"),
  look(),
  keys("<Space>pr", { interval_ms = 50 }),
  wait_for({ type = "window", title = "Choose a model / OpenCode Go" }),
  -- The list knows the last effort.
  expect({ type = "text", text = "high effort", window = 0 }),
  keys("l"),
  wait_for({ type = "text", text = "✓ high", window = 0 }),
  keys("2k"),
  keys("<CR>"),
  wait_for("I read both files, no effort."),
  expect("· 3 findings"),
}, vim.tbl_deep_extend("force", chat.open, { files = {
  ["some.patch"] = "--- a/notes.lua\n+++ b/notes.lua\n@@ -1,2 +1,2 @@\n local a = 1\n-return a\n+return a, 2\n"
    .. "--- /dev/null\n+++ b/other.lua\n@@ -0,0 +1 @@\n+local list = 1\n",
} }))
