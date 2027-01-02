-- Judge the change of an agent: read the explained hunks, send a comment back, and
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
  wait_for({ type = "window", filetype = "phenix-review" }),
  wait_for("Explain it with an agent?"),
  expect("0/3 seen"),
  keys("<CR>"),
  -- One hunk has two parts, and each stands below its own text.
  wait_for("0/4 seen"),
  expect("part 1 of 2"),
  expect("part 2 of 2"),
  expect("Build the greeting"),
  -- The explanation says nothing about the settings.
  expect("Not explained"),
  expect("settings.lua:1"),
  look(),
  -- Difftastic marks `greeting` in the changed line, but not `function`.
  lua([[local review = require("phenix.review")
    local function marked()
      local page, found = review.at(vim.api.nvim_get_current_win()), false
      for line, row in ipairs(page.rows) do
        review.colors(page, line, function(first, last, highlight)
          local text = row.text:sub(first + 1, last)
          if highlight == "PhenixReviewAddedText" then
            assert(not text:find("function", 1, true), text)
            found = found or text == "greeting"
          end
        end)
      end
      return found
    end
    assert(vim.wait(8000, marked), "no color from difftastic")]]),
  look(),
  -- The whole file, and language servers only on demand.
  keys("<CR>"),
  wait_for("Before"),
  lua([[assert(vim.bo[vim.fn.winbufnr(2)].buftype == "nofile", "language servers must not start by themselves")]]),
  keys("gl"),
  wait_for("After, the agent's file"),
  look(),
  keys("q"),
  wait_for("Not explained"),

  keys("<Tab><Tab><Tab>"),
  wait_for("3/4 seen"),
  expect("color = false"),
  -- What is seen is closed, and so is a part without anything left. These are folds
  -- like any other.
  expect("Print it · 1 hunk"),
  expect_no("src/main.lua:3"),
  look(),
  keys("zR"),
  wait_for("print(greet.greeting(arg[1]))"),
  -- The next page keeps what the user opened.
  keys("s"),
  wait_for("- return { color = true }"),
  lua([[assert(vim.fn.foldclosed(5) == -1, "a fold closed by itself")]]),
  keys("s"),
  -- One comment that names a line and, added from the code, a second one.
  keys("jc"),
  wait_for("settings.lua:1"),
  input("Why is this here?"),
  keys("<Esc><C-w>kjc"),
  wait_for("settings.lua:2"),
  input("Keep it."),
  look(),
  keys("<Esc><CR>"),
  wait_for("● settings.lua:1"),
  look(),
  -- Before and after are beside each other, and the cursor chooses one.
  keys("k0c"),
  wait_for("settings.lua:1 (before)"),
  keys("<Esc>q"),
  keys("s"),
  wait_for("- return { color = true }"),
  look(),
  keys("s"),

  -- The agent gets the comment with its places and the code.
  keys("S"),
  wait_for("I took the color setting out"),
  look(),
  keys("<Esc><Space>pd"),
  -- What the user has seen before and is still the same needs no second look.
  wait_for("Explain it with an agent?"),
  keys("<Down><CR>"),
  wait_for("3/3 seen"),
  expect("Every hunk is explained"),
  expect("Explained at"),
  look(),

  keys("A"),
  -- The cursor starts on "Cancel".
  wait_for({ type = "window", title = "into your checkout?", current = true }),
  look(),
  keys("2"),
  wait_for("Merged greeting"),
  lua([[assert(vim.fn.readfile("project/src/main.lua")[3] == "print(greet.greeting(arg[1]))")]]),
  wait_for("Nothing needs you"),
}, chat.open)
