-- Show and annotate diffs that no agent made, and let one explain them. That is only
-- offered if the code of the diff is here.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

local function patch(old, new)
  return ("Subject: Return more\n\n--- a/notes.lua\n+++ b/notes.lua\n@@ -1,2 +1,2 @@\n local a = 1\n-return %s\n+return %s\n")
    :format(old, new)
end

return scenario("review any diff", {
  lua([[
    local function git(...)
      local result = vim.system({ "git", "-c", "user.name=test", "-c", "user.email=test@localhost", ... }):wait()
      assert(result.code == 0, result.stderr)
    end
    git("init", "--quiet")
    git("add", "--all")
    git("commit", "--quiet", "--message", "first")
  ]]),
  -- A patch in a buffer, such as from a pipe, about code that is not here.
  keys(":edit foreign.patch<CR>"),
  keys(":%PhenixReview<CR>"),
  wait_for("does not apply here"),
  expect("Subject: Return more"),
  look(),
  keys("<CR>"),
  wait_for("only the lines on the page"),
  keys("jjc"),
  wait_for("notes.lua:2"),
  input("Why?"),
  keys("<Esc><CR>"),
  wait_for("1 comment to send"),
  keys("S"),
  wait_for("in the unnamed register"),
  lua([[assert(vim.fn.getreg('"'):find("notes.lua:2:\n```\nreturn other", 1, true), vim.fn.getreg('"'))]]),
  keys("A"),
  wait_for("Only a branch can be merged"),
  keys("q"),

  -- With a chat, but still without its code.
  chat.start,
  chat.ask("Hello"),
  wait_for("Phenix settled"),
  keys("<Esc>:PhenixReview foreign.patch<CR>"),
  wait_for("does not apply here"),
  keys("S"),
  wait_for("in the unnamed register"),
  keys("q"),

  -- Unless the user wants it.
  lua([[vim.schedule(function() require("phenix.review").review("foreign.patch", { ai = true }) end)]]),
  wait_for("an agent sees no more than that"),
  wait_for("What it returns"),
  keys("q"),

  -- This one fits, so there is the whole file, and a question. No is remembered.
  keys(":PhenixReview fits.patch<CR>"),
  wait_for("Explain it with an agent?"),
  expect("applies to your files"),
  look(),
  keys("<Down><CR>"),
  wait_for_no("Explain it with an agent?"),
  keys("<CR>"),
  wait_for("Before"),
  keys("q"),
  wait_for("<leader>pe lets an agent"),
  keys("q"),
  keys(":PhenixReview fits.patch<CR>"),
  wait_for("<leader>pe lets an agent"),
  expect_no("Explain it with an agent?"),
  keys("<Space>pe", { interval_ms = 50 }),
  wait_for("What it returns"),
  expect("Every hunk is explained"),
  look(),
  -- It is still there the next time.
  keys("q"),
  keys(":PhenixReview fits.patch<CR>"),
  wait_for("Every hunk is explained"),
  keys("jjc"),
  wait_for("notes.lua:2"),
  input("Good."),
  keys("<Esc><CR>S"),
  wait_for("About the patch fits.patch, which is not applied"),
  look(),

  -- A file that Git does not know stays here unless the user shares it. The agent
  -- asks for it all the same, and the user has already answered.
  lua([[vim.fn.writefile({ "key = 1" }, "secret.txt")]]),
  keys("<Esc>:PhenixReview --uncommitted<CR>"),
  wait_for("Not in Git: "),
  look(),
  keys("<CR>"),
  wait_for("The agent did not get"),
  expect("What it returns"),
  expect("Nothing else uses it"),
  expect("Not explained"),
  expect_no("···"),
  look(),
  keys("q"),
  lua([[vim.fn.delete("secret.txt")]]),

  -- The whole file shows the exact text, whatever plugins do to such files.
  lua([[vim.fn.writefile({ "*a.txt*", ("="):rep(78), "press `s`" }, "a.txt")
    vim.fn.writefile({ "# Title", "", "- press `s`" }, "a.md")]]),
  lua([[vim.schedule(function() require("phenix.review").review("--uncommitted", { ai = false }) end)]]),
  wait_for("a.md"),
  lua([[require("phenix.review.code").open(require("phenix.review").at(vim.api.nvim_get_current_win()), "a.txt", "new", 1)]]),
  wait_for("press `s`"),
  expect(("="):rep(60)),
  keys("q"),
  lua([[require("phenix.review.code").open(require("phenix.review").at(vim.api.nvim_get_current_win()), "a.md", "new", 1, true)]]),
  wait_for("After, your file"),
  expect("- press `s`"),
  expect("# Title"),
  keys("q"),
  -- A comment on the line of a file names the file.
  wait_for("a.md"),
  keys("ggjc"),
  wait_for("Comment"),
  look(),
  keys("<Esc>q"),
  keys("q"),
  lua([[vim.fn.delete("a.txt") vim.fn.delete("a.md")]]),

  -- The files as they are now. R shows what changed after that.
  lua([[vim.fn.writefile({ "local a = 1", "return a + 1" }, "notes.lua")]]),
  lua([[vim.schedule(function() require("phenix.review").review("--uncommitted", { ai = false }) end)]]),
  wait_for("return a + 1"),
  lua([[vim.fn.writefile({ "local a = 1", "return a + 2" }, "notes.lua")]]),
  keys("R"),
  wait_for("return a + 2"),
}, vim.tbl_deep_extend("force", chat.open, { files = {
  ["foreign.patch"] = patch("something", "other"),
  ["fits.patch"] = patch("a", "a, 2"),
} }))
