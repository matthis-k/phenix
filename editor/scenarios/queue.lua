-- The queue has only what needs the user, and one key goes through it.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

local function new_chat(number, prompt)
  return { keys("<Esc><Space>pn"), wait_for(number .. " session"), chat.ask(prompt) }
end

return scenario("go through what needs me", {
  keys("<Space>pq"),
  wait_for("Nothing needs you"),
  keys("q"),

  chat.start,
  chat.ask("How should sessions run?"),
  wait_for("I would take the second one."),
  -- Its answer is on the screen, so it is not in the queue.
  expect_no("needs you"),

  new_chat(2, "Rewrite everything"),
  wait_for("sign-in needed"),
  wait_for("◆ 1 needs you"),

  new_chat(3, "Deploy the service"),
  wait_for("Permission"),
  wait_for("◆ 2 need you"),
  look(),

  -- The list beside the code. The question stays open.
  lua([[vim.api.nvim_set_current_win(vim.fn.win_findbuf(vim.fn.bufnr("notes.lua"))[1])]]),
  keys("<Space>pq"),
  wait_for({ type = "window", filetype = "phenix-queue", current = true }),
  expect("waits for your approval"),
  look(),

  -- The most urgent first, then the next one.
  keys("<Space>pj"),
  wait_for({ type = "window", filetype = "phenix-select", current = true }),
  -- The cursor is on "Deny", so that Enter alone allows nothing.
  keys("1"),
  wait_for("Deployed."),
  keys("<Esc><Space>pj"),
  wait_for("Rewrite everything"),
  wait_for("◆ 1 needs you"),
  look(),

  -- An answer that arrives while the editor is in the background waits, too.
  keys("<Esc>H"),
  wait_for("I would take the second one."),
  lua([[vim.api.nvim_exec_autocmds("FocusLost", {})]]),
  chat.ask("And in one process?"),
  wait_for({ type = "text", text = "finished" }),
  look(),
  lua([[vim.api.nvim_exec_autocmds("FocusGained", {})]]),
  wait_for_no("finished"),
  expect("◆ 1 needs you"),
}, chat.open)
