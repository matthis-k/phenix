-- The beginning of the chat scenarios: a chat window whose agent answers from
-- `agent.lua`. Use `chat.start`, or `chat.start_with_plan` for an account with
-- limits, as the first step and `chat.open` as options.
local file = assert(io.open(vim.fs.joinpath(vim.fs.dirname(arg[1]), "support/agent.lua")))
local agent = file:read("*a")
file:close()

---@param option? string for the agent
local function start_with(option)
  return {
    lua(([[
      require("phenix_nvim.runtime").disconnect()
      require("phenix_nvim").setup({ command = vim.v.progpath, width = 0.55,
        args = { "--headless", "-u", "NONE", "-i", "NONE", "-l", vim.fn.getcwd() .. "/agent.lua", "%s" } })
    ]]):format(option or "")),
    keys(":Phenix<CR>"),
    wait_for({ type = "window", filetype = "markdown", current = true }),
  }
end

---Write a prompt and send it.
local function ask(text)
  return { keys("i"), input(text), keys("<Esc><CR>", { interval_ms = 50 }) }
end

return {
  start = start_with(),
  start_with_plan = start_with("plan"),
  ask = ask,
  open = { size = { 150, 40 }, files = { ["agent.lua"] = agent, ["notes.lua"] = "local a = 1\nreturn a\n" },
    arguments = { "notes.lua" } },
}
