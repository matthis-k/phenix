-- Judge the change of an agent: read the explained hunks, send a note back, and
-- merge what the agent made of it.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

return scenario("review what an agent changed", {
  chat.start,
  chat.ask("Repair the greeting without a name"),
  wait_for("The change is ready for you."),
  wait_for("◆ 1 needs you"),
  keys("<Esc><Space>pq"),
  wait_for("review its change"),
  look(),
  keys("<CR>"),
  wait_for({ type = "window", filetype = "phenix-review", current = true }),
  wait_for("0/3 seen"),
  expect("Build the greeting"),
  -- The explanation says nothing about the settings.
  expect("Not explained"),
  expect("settings.lua:1"),
  look(),
  lua([[assert(vim.bo[vim.fn.winbufnr(2)].buftype == "nofile", "language servers must not start by themselves")]]),
  keys("gl"),
  wait_for("After, the agent's file"),

  keys("<Tab><Tab>"),
  wait_for("2/3 seen"),
  expect("color = false"),
  -- What changed in the second line is out of sight, and marked.
  expect_no("words before"),
  lua([[local marks = vim.api.nvim_buf_get_extmarks(vim.fn.winbufnr(3),
    vim.api.nvim_get_namespaces()["phenix-review-cut"], 0, -1, {})
    assert(#marks == 1 and marks[1][2] == 1, vim.inspect(marks))]]),
  keys("<CR>gw"),
  wait_for("after"),
  look(),
  lua([[assert(#vim.api.nvim_buf_get_extmarks(vim.fn.winbufnr(3),
    vim.api.nvim_get_namespaces()["phenix-review-cut"], 0, -1, {}) == 0)]]),
  keys("gw"),
  lua([[assert(vim.fn.diff_filler(1) == 0, "another file is still in the comparison")]]),
  keys("<CR>c"),
  wait_for("keeps it"),
  input("Why is this here? Keep the color."),
  keys("<Esc><CR>"),
  wait_for("Your notes"),
  look(),

  -- The agent gets the note with its place and the code.
  keys("S"),
  wait_for("I took the color setting out"),
  look(),
  keys("<Esc><Space>pd"),
  -- What the user has seen before and is still the same needs no second look.
  wait_for("2/2 seen"),
  expect("Every hunk is explained"),
  expect("Explained at"),
  look(),

  keys("A"),
  wait_for("Merge "),
  keys("m"),
  wait_for("Merged greeting"),
  lua([[assert(vim.fn.readfile("project/src/main.lua")[3] == "print(greet.greeting(arg[1]))")]]),
  wait_for("Nothing needs you"),
}, chat.open)
