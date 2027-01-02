-- One question with a few answers. It has the interface of `vim.ui.select`.
local colors = require("phenix_nvim.ui.colors")
local grid = require("phenix_nvim.ui.grid")
local rows = require("phenix_nvim.ui.rows")
local view = require("phenix_nvim.ui.view")

local M = {}
-- Lines longer than this are hard to read.
local TEXT_WIDTH = 78

---What a question can say besides `prompt` and `format_item`. Other
---implementations of `vim.ui.select` ignore it.
---@class phenix.SelectOptions
---@field label? fun(item: any): string instead of `format_item`, which has the columns in its text
---@field cells? fun(item: any): phenix.Cell[] columns behind the label
---@field columns? string[] names of the columns, the label first
---@field current? fun(item: any): boolean marks the answer in use, where the cursor starts
---@field text? string what the question is about, wrapped and never shortened
---@field title? string for the border, if `prompt` is not it
---@field sudden? boolean it comes without the user having asked

---@class phenix.Question
---@field close fun() answer nothing
---@field buffer? integer once the question shows

local function label_of(item, options)
  local format = options.phenix and options.phenix.label or options.format_item
  return (rows.clean(format and format(item) or tostring(item)):gsub("\n", " "))
end

---@param items any[]
---@param options? { prompt?: string, format_item?: fun(item: any): string, phenix?: phenix.SelectOptions }
---@param callback fun(item: any?, index: integer?)
---@return phenix.Question
function M.select(items, options, callback)
  options = options or {}
  local more = options.phenix or {}
  local title = vim.trim((options.prompt or "Select"):gsub("%s+", " ")):gsub(":$", "")
  local text = more.text
  title = more.title or title
  -- The border holds one line. A longer question stands above its answers.
  if not text and vim.fn.strdisplaywidth(title) > math.min(60, vim.o.columns - 12) then
    title, text = "Question", title
  end

  local labels, start = {}, nil
  for index, item in ipairs(items) do
    labels[index] = label_of(item, options)
    if more.current and more.current(item) then start = start or index end
  end
  local numbered = #items <= 9

  local function body()
    if not text then return {} end
    local _, lines = vim.o.columns, vim.o.lines - vim.o.cmdheight - 4
    for _, width in ipairs({ math.min(TEXT_WIDTH, vim.o.columns - 6), vim.o.columns - 6 }) do
      local wrapped = rows.wrap(text, width)
      if #wrapped + #items + 1 <= lines then return wrapped end
    end
  end

  if text and not body() then
    vim.notify("The question is too long to show completely, so it counts as not answered.",
      vim.log.levels.WARN, { title = "Phenix" })
    callback(nil, nil)
    return { close = function() end }
  end

  local function draw(self)
    local words = vim.split(self.query:lower(), "%s+", { trimempty = true })
    local result = {}
    for _, line in ipairs(body() or rows.wrap(text, math.max(1, vim.o.columns - 6))) do
      result[#result + 1] = { { " " .. line .. " " } }
    end
    if #result > 0 then result[#result + 1] = { { "" } } end
    local columns, found = grid.new(), {}
    if more.columns then
      columns:measure(vim.tbl_map(function(name) return { { name } } end, more.columns))
    end
    for index, item in ipairs(items) do
      local cells = { { { labels[index] } } }
      vim.list_extend(cells, more.cells and more.cells(item) or {})
      local plain = rows.line(vim.iter(cells):flatten(1):totable()):lower()
      if vim.iter(words):all(function(word) return plain:find(word, 1, true) ~= nil end) then
        columns:measure(cells)
        found[#found + 1] = { index = index, cells = cells }
      end
    end
    if more.columns then
      result[#result + 1] = columns:row({ (start and "   " or " ") .. (numbered and "  " or "") },
        vim.tbl_map(function(name) return { { name, colors.MUTED } } end, more.columns))
    end
    for _, entry in ipairs(found) do
      -- Room for the mark only if there is one.
      local mark = entry.index == start and { " ✓ ", "DiagnosticOk" } or { start and "   " or " " }
      local row = columns:row(mark, entry.cells)
      if numbered then table.insert(row, 2, { entry.index .. " ", colors.MUTED }) end
      row = rows.fit(row, math.max(1, vim.o.columns - 4))
      row.key = entry.index
      result[#result + 1] = row
    end
    if #found == 0 then result[#result + 1] = { { " nothing matches", colors.MUTED } } end
    return { rows = result, start = start, page = self.query }
  end

  local settled = false
  local function settle(index)
    if settled then return end
    settled = true
    callback(index and items[index] or nil, index)
  end
  local keys = {
    { "<CR>", "choose", function(self, row)
      if row then self.finish(function() settle(row.key) end) end
    end },
  }
  if numbered then
    for index = 1, #items do
      keys[#keys + 1] = { tostring(index), nil, function(self)
        self.finish(function() settle(index) end)
      end }
    end
  end

  local question, opened, cancel = {}, nil, nil
  function question.close()
    if opened then opened.close() else
      if cancel then cancel() end
      settle(nil)
    end
  end
  local function open()
    if settled then return end
    opened = view.open({ title = title, draw = draw, keys = keys, filetype = "phenix-select",
      digits = numbered, filter = true, leave = "cancel", sudden = more.sudden, modal = not more.sudden,
      on_close = function() settle(nil) end })
    question.buffer = opened.buffer
  end
  if more.sudden then cancel = view.when_free(open) else open() end
  return question
end

return M
