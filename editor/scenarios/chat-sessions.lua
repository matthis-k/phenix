-- One window holds several chats, and a session that another one started opens
-- in it like any other.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

return scenario("swap chats and write to a sub-session", {
  chat.start,
  chat.ask("Please split this"),
  wait_for("I started two sessions."),
  wait_for("I thanked write-tests."),
  -- They are done, so nothing is said about them above the chat.
  expect("2 subagents"),
  expect_no("agents running"),

  -- A second chat in the same window. Its draft stays while another one shows.
  keys("<Space>pn"),
  wait_for("2 session 2"),
  keys("i"),
  input("a draft"),
  keys("<Esc>H", { interval_ms = 50 }),
  wait_for("I started two sessions."),
  expect_no("a draft"),
  keys("L"),
  wait_for("a draft"),
  look(),
  keys("H"),
  wait_for("I started two sessions."),

  keys("<Space>pw"),
  wait_for("└ review-parser"),
  look(),
  keys("review<CR>", { interval_ms = 50 }),
  wait_for("Done: review-parser."),
  expect("From orchestrator"),
  expect("3 review-parser"),
  chat.ask("Look at the names too"),
  wait_for("I would take the second one."),
  look(),

  -- The line that names the orchestrator leads back to it.
  keys("<C-w>kgg<CR>", { interval_ms = 50 }),
  wait_for("I started two sessions."),

  -- Closing ends nothing.
  keys("<Space>px"),
  wait_for_no("Please split this"),
  keys("<Space>pS"),
  wait_for("Please split this"),
}, chat.open)
