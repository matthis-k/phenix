-- What Neovim reported: `:messages`, and notifications that may be gone already.
local notifications = {}
local snacks = package.loaded.snacks
if snacks and snacks.notifier then
  for _, item in ipairs(snacks.notifier.get_history({ reverse = false })) do
    notifications[#notifications + 1] = {
      time = os.date("%H:%M:%S", math.floor(item.added)),
      level = item.level,
      title = item.title,
      message = item.msg,
    }
  end
end
local messages = vim.api.nvim_exec2("messages", { output = true }).output
return vim.json.encode({ notifications = notifications, messages = vim.split(messages, "\n") })
