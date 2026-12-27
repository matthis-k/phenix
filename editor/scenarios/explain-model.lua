-- Who explains a diff: the model that new chats start with, one by its name, or one
-- from the list. The open chat keeps its own.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

local function review(ai)
  return lua(([[vim.schedule(function()
    vim.fn.delete(vim.fn.stdpath("state") .. "/phenix-review", "rf")
    require("phenix.review").review("some.patch", { ai = %s })
  end)]]):format(ai))
end

return scenario("choose the model that explains a diff", {
  chat.start_with_plan,
  keys("<Esc>"),
  -- Nobody chose a model yet.
  review("true"),
  wait_for({ type = "window", title = "Choose a model" }),
  keys("q"),
  wait_for_no({ type = "window", title = "Choose a model" }),
  wait_for("<leader>pe lets an agent"),
  keys("q"),

  review('"opencode/GLM 5.3-Flash"'),
  wait_for("says s-1"),
  keys("q"),
  -- Never another model than the one with that name.
  review('"opencode/glm-5"'),
  wait_for({ type = "window", title = "Choose a model" }),
  wait_for("There is no model opencode/glm-5"),
  look(),
  keys("gg<CR>"),
  wait_for({ type = "window", title = "Choose a model / OpenCode Go" }),
  -- The limits of the account are above the models.
  wait_for({ type = "text", text = "month 12% · 5h", window = 0 }),
  look({ window = 0 }),
  keys("G<CR>"),
  -- Only the key asks for the effort, too.
  wait_for("says s-2"),

  -- The key always asks. What is there stays until the new one is complete.
  keys("<Space>pe", { interval_ms = 50 }),
  wait_for({ type = "window", title = "Choose a model" }),
  look(),
  keys("q"),
  wait_for_no({ type = "window", title = "Choose a model" }),
  expect("says s-2"),
  keys("<Space>pe", { interval_ms = 50 }),
  wait_for({ type = "window", title = "Choose a model / OpenCode Go" }),
  keys("<CR>"),
  -- Without this answer nothing starts.
  wait_for("Effort of OpenCode Go / GLM 5.3-Flash"),
  keys("<Esc>"),
  wait_for_no("Effort of OpenCode Go"),
  expect("says s-2"),
  keys("<Space>pe", { interval_ms = 50 }),
  wait_for({ type = "window", title = "Choose a model / OpenCode Go" }),
  keys("<CR>"),
  wait_for("Effort of OpenCode Go"),
  keys("<CR>"),
  wait_for("says s-3"),
  keys("q"),
  -- The first choice counts for the next time.
  review("true"),
  wait_for("says s-4"),
  keys("q"),
  wait_for("1 new chat"),
}, vim.tbl_deep_extend("force", chat.open, { files = {
  ["some.patch"] = "--- a/notes.lua\n+++ b/notes.lua\n@@ -1,2 +1,2 @@\n local a = 1\n-return a\n+return a, 2\n",
} }))
