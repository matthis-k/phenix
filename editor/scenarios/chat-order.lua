-- Text and tool calls stay in the order they happened.
local chat = loadfile(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/chat.lua"), "t", getfenv(1))()

return scenario("follow what the agent does step by step", {
  chat.start,
  chat.ask("Fix the parser"),
  wait_for("The test passes."),
  -- One paragraph or tool per line, without the lines between them.
  lua([[
    local lines = {}
    for _, win in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
      if vim.w[win].phenix_sidebar_role == "transcript" then
        lines = vim.api.nvim_buf_get_lines(vim.api.nvim_win_get_buf(win), 0, -1, false)
      end
    end
    local shown = {}
    for _, line in ipairs(lines) do
      if line ~= "" then shown[#shown + 1] = line:match("^ ▸ (.-)%s%s") or line end
    end
    assert(vim.deep_equal(shown, { "You", "Fix the parser", "Assistant", "I read the test first.",
      "Read tests/parser.lua", "Now I edit the parser.", "Edit lua/parser.lua", "$ tests", "The test passes." }), vim.inspect(shown))
  ]]),
  look(),
}, chat.open)
