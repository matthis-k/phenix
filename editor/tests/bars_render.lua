local render = require("phenix.bars").render_part
local tabline = require("phenix.bars.defaults.tabline")
local buf = vim.api.nvim_get_current_buf()
vim.api.nvim_buf_set_name(buf, "phenix-bars-render-test.lua")

local ns = vim.api.nvim_create_namespace("phenix-bars-render-test")
local severity = vim.diagnostic.severity.ERROR
vim.diagnostic.set(ns, buf, { { lnum = 0, col = 0, severity = severity, message = "test error" } })
tabline.init_cache()
local function eval(format, use_tabline)
  return vim.api.nvim_eval_statusline(format, { use_tabline = use_tabline, highlights = true, maxwidth = 80 })
end

local output = eval(render(tabline.buffer(buf)), true)
local sign = require("constants").signs.diagnostics[severity].text
assert(output.str:find("1 " .. vim.fn.strcharpart(sign, 0, 1), 1, true), "missing tabline diagnostic sign")
vim.diagnostic.reset(ns, buf)

vim.api.nvim_set_hl(0, "TblCurrentBuffer", { bg = 0x112233 })
local function icon_group()
  return assert(render(tabline.buffer(buf)):match("%%#(PhenixTabIcon_[%w_]+)#"))
end
local icon = icon_group()
local function icon_bg()
  return vim.api.nvim_get_hl(0, { name = icon, create = false }).bg
end
assert(icon_bg() == 0x112233, "icon group must use the tab background")
vim.api.nvim_set_hl(0, icon, {})
vim.api.nvim_exec_autocmds("ColorScheme", { pattern = "phenix-bars-render-test" })
assert(icon_group() == icon and icon_bg() == 0x112233, "same-color scheme must recreate cleared icon group")

vim.api.nvim_set_hl(0, "PhenixBarsParentTest", { fg = 0x112233 })
vim.api.nvim_set_hl(0, "PhenixBarsChildTest", { fg = 0x445566 })
local highlighted = eval(render({
  children = {
    {
      hl = "PhenixBarsParentTest",
      child_sep = "|",
      children = {
        { children = { { hl = "PhenixBarsChildTest", text = "a" }, { text = "b" } } },
        { text = "hidden", enabled = function() return false end },
        { text = "c" },
      },
    },
    { text = "d" },
  },
}), true)
assert(highlighted.str == "ab|cd", "disabled callback part must not render")
local function group_at(offset)
  local group
  for _, segment in ipairs(highlighted.highlights) do
    if segment.start <= offset then
      group = segment.group
    end
  end
  return group
end
assert(group_at(0) == "PhenixBarsChildTest", "child must use its own highlight")
for offset = 1, 3 do
  assert(group_at(offset) == "PhenixBarsParentTest", "descendant and separator must restore parent highlight")
end
assert(group_at(4) == "TabLineFill", "parent highlight must not leak into its sibling")
print("phenix-bars rendering regressions passed")
