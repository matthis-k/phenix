-- A picker that works like choosing a file in a set of folders: aligned
-- folders at the top, entries inside, one key to go in, one to go back, one to
-- accept and one to filter. An entry can be accepted as it is or opened, too.
-- Folder contents may arrive later. It knows nothing about models or accounts.
local colors = require("phenix_nvim.ui.colors")
local grid = require("phenix_nvim.ui.grid")
local rows = require("phenix_nvim.ui.rows")
local view = require("phenix_nvim.ui.view")

local M = {}
local WIDTH, HEIGHT = 76, 20
-- What the columns behind the label need at least.
local BESIDE_LABEL = 28

---@class PhenixTreeEntry
---@field label string
---@field detail? string
---@field current? boolean marks the entry in use
---@field setting? string its setting, shown behind the detail
---@field variants? PhenixTreeEntry[] the same with each setting, one level below
---@field value any passed to `on_choose`
---@field run? fun() an action instead of a choice; the picker stays open

---@class PhenixTreeFolder
---@field id string
---@field label string
---@field icon? { [1]: string, [2]: string? } one cell wide
---@field cells? phenix.Cell[] the columns behind the label
---@field routes? { cells: phenix.Cell[], run?: fun() }[] a row for each,
---  instead of one with `cells`. Enter runs it, or opens the folder.
---@field section? integer index into `sections`, 1 if absent
---@field loading? boolean
---@field message? string shown above the entries, such as a problem
---@field bar? phenix.Cell shown instead of the note
---@field entries PhenixTreeEntry[]
---@field removable? boolean whether `remove` applies to it

---@class PhenixTreeOptions
---@field title string
---@field note? string
---@field warning? string shown instead of the note and of every `bar`
---@field folders PhenixTreeFolder[]
---@field sections? { title: string, columns: string[] }[] headings that group the folders
---@field open? string folder to start in
---@field on_choose fun(value: any)
---@field on_cancel fun()
---@field on_reload? fun(folder: PhenixTreeFolder?)
---@field variants? string what the variants of an entry differ in
---@field remove? { label: string, run: fun(folder: PhenixTreeFolder) } what "x" does to a folder

local function matches(text, words)
  text = text:lower()
  return vim.iter(words):all(function(word) return text:find(word, 1, true) ~= nil end)
end

-- What a row of the list stands for, before it has its columns.
---@class phenix.tree.Item
---@field key string
---@field label string
---@field cells? phenix.Cell[]
---@field current? boolean
---@field up? boolean the way back
---@field folder? PhenixTreeFolder
---@field entry? PhenixTreeEntry
---@field parent? PhenixTreeFolder of the entry
---@field run? fun()
---@field icon? phenix.Chunk
---@field heading? { title: string, columns: string[] }

---@param options PhenixTreeOptions
function M.open(options)
  local folders = options.folders
  local picker

  local function find(id)
    for _, candidate in ipairs(folders) do
      if candidate.id == id then return candidate end
    end
  end
  local folder = options.open and find(options.open) or nil

  local function entries_of(parent, prefix, words, result)
    for index, entry in ipairs(parent.entries) do
      local label = prefix .. entry.label
      if not (prefix ~= "" and entry.run) and matches(label .. " " .. (entry.detail or ""), words) then
        local cells = {}
        if entry.detail then cells[1] = { { entry.detail, colors.MUTED } } end
        if entry.setting then
          cells = { cells[1] or {}, { { entry.setting, "Special" } } }
        elseif entry.variants then
          cells = { cells[1] or {}, { { options.variants .. " ›", colors.MUTED } } }
        end
        result[#result + 1] = { key = parent.id .. "\0" .. entry.label .. "\0" .. index,
          label = label, cells = cells, current = entry.current, entry = entry, parent = parent }
      end
    end
  end

  local function folders_of(words, result)
    for index, section in ipairs(options.sections or { false }) do
      local heading = #words == 0 and section or nil
      for _, candidate in ipairs(folders) do
        if (candidate.section or 1) == index and matches(candidate.label, words) then
          local routes = candidate.loading and { { cells = { { { "loading…", colors.MUTED } } } } }
            or candidate.routes or { { cells = candidate.cells } }
          for number, route in ipairs(routes) do
            result[#result + 1] = {
              key = candidate.id .. (number > 1 and "\0" .. number or ""),
              label = candidate.label, icon = candidate.icon, cells = route.cells,
              run = route.run, folder = candidate, heading = heading }
            heading = nil
          end
        end
      end
    end
  end

  ---@return phenix.tree.Item[]
  local function collect(query)
    local words = vim.split(query:lower(), "%s+", { trimempty = true })
    local result = {}
    if folder then
      if #words == 0 then result[1] = { key = "..", label = "..", up = true } end
      entries_of(folder, "", words, result)
      return result
    end
    folders_of(words, result)
    -- Filtering at the top searches inside every folder.
    if #words > 0 then
      for _, candidate in ipairs(folders) do entries_of(candidate, candidate.label .. "/", words, result) end
    end
    return result
  end

  -- One grid for all sections, so that their columns line up.
  local function arranged(items, width)
    local columns = grid.new()
    for _, item in ipairs(items) do
      columns:measure(vim.list_extend({ { { item.label } } }, item.cells or {}))
      if item.heading then
        columns:measure({ { { item.heading.title } } })
        columns:measure(vim.list_extend({ {} },
          vim.tbl_map(function(name) return { { name } } end, item.heading.columns)))
      end
    end
    local widest = math.max(12, width - BESIDE_LABEL)
    columns.widths[1] = math.min(columns.widths[1] or 0, widest)
    local result = {}
    for _, item in ipairs(items) do
      if item.heading then
        if #result > 0 then result[#result + 1] = { { "" } } end
        local names = { { { item.heading.title, "Title" } } }
        for _, name in ipairs(item.heading.columns) do names[#names + 1] = { { name, colors.MUTED } } end
        result[#result + 1] = columns:row({ "   " }, names)
      end
      local lead = item.current and { " ✓ ", "DiagnosticOk" }
        or item.icon and { " " .. item.icon[1] .. " ", item.icon[2] } or { "   " }
      local group = (item.folder or item.up) and "Directory" or item.entry.run and "Special" or nil
      local label = item.cells and #item.cells > 0 and rows.truncate(item.label, widest) or item.label
      local row = rows.fit(columns:row(lead, vim.list_extend({ { { label, group } } }, item.cells or {})), width)
      row.key, row.item = item.key, item
      result[#result + 1] = row
    end
    return result
  end

  ---@param self phenix.View
  local function draw(self)
    local width, query = self.width(), self.query
    local items = collect(query)
    local result = {}
    local warning = options.warning and { { options.warning, "DiagnosticWarn" } }
    -- The bar of a folder takes the place of the warning, which must not get lost.
    if query == "" and warning and folder and folder.bar then
      result[1] = { { " " }, warning[1] }
    end
    local problem = folder and not folder.loading and folder.message
    if problem then
      for _, line in ipairs(rows.wrap(problem, width - 2)) do
        result[#result + 1] = { { " " .. line, "DiagnosticWarn" } }
      end
      result[#result + 1] = { { "" } }
    end
    vim.list_extend(result, arranged(items, width))
    if folder and folder.loading then
      result[#result + 1] = { { "   loading…", colors.MUTED } }
    elseif #items == 0 or (folder and #folder.entries == 0 and not problem) then
      result[#result + 1] = { { query ~= "" and "   nothing matches" or "   empty", colors.MUTED } }
    end
    -- Start at the entry in use, else below the way back.
    local start
    for _, item in ipairs(items) do
      if item.current then start = item.key break end
    end
    if not start and items[1] then start = (items[1].up and items[2] or items[1]).key end
    return {
      rows = result,
      start = start,
      page = (folder and folder.id or "") .. "\0" .. query,
      bar = folder and folder.bar or warning or options.note and { { options.note, colors.MUTED } } or nil,
      title = options.title .. (folder and folder.parent and " / " .. folder.parent.label or "")
        .. (folder and " / " .. folder.label or ""),
    }
  end

  ---@param self phenix.View
  local function enter(self, target)
    if target and not target.parent then self.remember("\0", target.id) end
    folder = target
    self.reset_query()
    self.refresh()
  end

  local function back(self)
    if self.query ~= "" then self.set_query("") return end
    if folder then enter(self, folder.parent) end
  end

  -- "x" belongs to the folder that is open or selected.
  local function removable(row)
    local target = folder or row and row.item.folder
    return options.remove and target and target.removable and target or nil
  end

  local function choose(self, row)
    if not row then return end
    local item = row.item
    if item.up then back(self)
    elseif item.run then item.run()
    elseif item.folder then enter(self, item.folder)
    elseif item.entry.run then item.entry.run()
    else self.finish(function() options.on_choose(item.entry.value) end) end
  end

  -- Going in never accepts anything.
  local function go_in(self, row)
    local item = row and row.item
    if not item then return end
    if item.up then back(self)
    elseif item.folder then enter(self, item.folder)
    elseif item.entry.variants then
      enter(self, { id = item.key, label = item.entry.label, entries = item.entry.variants,
        parent = item.parent, bar = item.parent.bar })
    end
  end

  picker = view.open({
    title = options.title,
    filetype = "phenix-tree",
    width = WIDTH,
    max_height = HEIGHT,
    filter = true,
    draw = draw,
    on_close = options.on_cancel,
    keys = {
      { "<CR>", "choose", choose },
      { { "l", "<Right>" }, "open", go_in, help = "open, without choosing",
        when = function(_, row) return row ~= nil and row.item.folder ~= nil end },
      { { "l", "<Right>" }, options.variants, go_in, help = false,
        when = function(_, row) return row ~= nil and row.item.entry ~= nil and row.item.entry.variants ~= nil end },
      { { "h", "<Left>", "<BS>", "-" }, "back", back, when = function() return folder ~= nil end },
      { "x", options.remove and options.remove.label, function(_, row)
        local target = removable(row)
        if target then options.remove.run(target) end
      end, when = function(_, row) return removable(row) ~= nil end },
      { "r", "reload", function()
        if options.on_reload then options.on_reload(folder and folder.parent or folder) end
      end },
    },
  })

  return {
    refresh = picker.refresh,
    enter = function(id) if picker.valid() then enter(picker, find(id)) end end,
    choose = function(value) picker.finish(function() options.on_choose(value) end) end,
    close = picker.close,
    valid = picker.valid,
  }
end

return M
