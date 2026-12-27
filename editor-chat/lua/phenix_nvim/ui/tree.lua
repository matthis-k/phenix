-- A picker that works like choosing a file in a set of folders: aligned
-- folders at the top, entries inside, one key to go in, one to go back, one to
-- accept and one to filter. An entry can be accepted as it is or opened, too.
-- Folder contents may arrive later. It knows nothing about models or accounts.
local surface = require("phenix_nvim.ui.auth").surface

local colors = require("phenix_nvim.ui.colors")

local M = {}
local namespace = vim.api.nvim_create_namespace("phenix-tree")

-- Text with its highlight group. A cell is a list of them.
---@alias PhenixTreeCell { [1]: string, [2]: string? }[]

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
---@field cells? PhenixTreeCell[] the columns behind the label
---@field routes? { cells: PhenixTreeCell[], run?: fun() }[] a row for each,
---  instead of one with `cells`. Enter runs it, or opens the folder.
---@field section? integer index into `sections`, 1 if absent
---@field loading? boolean
---@field message? string shown above the entries, such as a problem
---@field bar? PhenixTreeCell shown instead of the note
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
  for _, word in ipairs(words) do
    if not text:find(word, 1, true) then return false end
  end
  return true
end

---@param options PhenixTreeOptions
function M.open(options)
  local width = math.min(76, vim.o.columns - 4)
  local buffer, win, close_window = surface(options.title, { "" }, width, {
    height = math.min(20, math.max(8, vim.o.lines - 8)), filetype = "phenix-tree",
  })
  vim.wo[win].cursorline = true
  local folders = options.folders
  local folder, query, settled = nil, "", false
  local rows, prompt, placed = {}, nil, nil
  -- The selected row of each view, so that going back returns to the folder
  -- that was open and late contents do not move the selection.
  local selected = {}

  local function find(id)
    for _, candidate in ipairs(folders) do
      if candidate.id == id then return candidate end
    end
  end
  folder = options.open and find(options.open) or nil

  local function collect()
    local words = vim.split(query:lower(), "%s+", { trimempty = true })
    local result = {}
    local function entries(parent, prefix)
      for index, entry in ipairs(parent.entries) do
        local label = prefix .. entry.label
        if not (prefix ~= "" and entry.run)
          and matches(label .. " " .. (entry.detail or ""), words)
        then
          result[#result + 1] = { key = parent.id .. "\0" .. entry.label .. "\0" .. index,
            label = label, detail = entry.detail, current = entry.current, entry = entry, parent = parent }
        end
      end
    end
    if folder then
      if #words == 0 then result[1] = { key = "..", label = "..", up = true } end
      entries(folder, "")
      return result
    end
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
    -- Filtering at the top searches inside every folder.
    if #words > 0 then
      for _, candidate in ipairs(folders) do entries(candidate, candidate.label .. "/") end
    end
    return result
  end

  local function view_key()
    return (folder and folder.id or "") .. "\0" .. query
  end

  local function cursor_row()
    local line = vim.api.nvim_win_get_cursor(win)[1]
    for index, row in ipairs(rows) do
      if row.line == line then return row, index end
    end
  end

  -- Include the heading or message above the first row.
  local function show_top()
    vim.api.nvim_win_call(win, function() vim.fn.winrestview({ topline = 1 }) end)
  end

  local function render()
    if settled or not vim.api.nvim_win_is_valid(win) then return end
    rows = collect()
    local lines, marks = {}, {}
    local function add(text, group)
      lines[#lines + 1] = text
      if group then marks[#marks + 1] = { #lines - 1, 0, #text, group } end
    end
    -- The winbar stays in place while a long folder scrolls.
    local bar = query ~= "" and { { "/ " .. query, "Special" } }
      or folder and folder.bar or options.warning and { { options.warning, "DiagnosticWarn" } }
      or { { options.note or "", colors.MUTED } }
    local shown = table.concat(vim.tbl_map(function(part)
      return part[1] == "" and "" or "%#" .. (part[2] or "Normal") .. "#" .. part[1]:gsub("%%", "%%%%")
    end, bar))
    vim.wo[win].winbar = shown ~= "" and " " .. shown or ""
    -- The bar of a folder takes the place of the warning, which must not get lost.
    if query == "" and options.warning and folder and folder.bar then
      add(" " .. options.warning, "DiagnosticWarn")
    end
    local problem = folder and not folder.loading and folder.message
    if problem then
      for _, line in ipairs(vim.split(problem, "\n", { plain = true })) do
        add(" " .. line, "DiagnosticWarn")
      end
      add("")
    end

    -- One grid for all groups, so that their columns line up.
    local widths = {}
    local function measure(column, text)
      widths[column] = math.max(widths[column] or 0, vim.fn.strdisplaywidth(text))
    end
    local function plain(cell)
      return table.concat(vim.tbl_map(function(part) return part[1] end, cell))
    end
    for _, row in ipairs(rows) do
      row.cells = row.cells or row.detail and { { { row.detail, colors.MUTED } } } or {}
      local setting = row.entry and row.entry.setting
      if setting then
        row.cells = { row.cells[1] or {}, { { setting, "Special" } } }
      elseif row.entry and row.entry.variants then
        row.cells = { row.cells[1] or {}, { { options.variants .. " ›", colors.MUTED } } }
      end
      measure(0, row.label)
      for column, cell in ipairs(row.cells) do measure(column, plain(cell)) end
      if row.heading then
        measure(0, row.heading.title)
        for column, name in ipairs(row.heading.columns) do measure(column, name) end
      end
    end
    widths[0] = math.min(widths[0] or 0, width - 28)

    -- `cells` starts with the first column. The last one is not padded.
    local function add_row(lead, cells)
      local text = lead[1]
      local parts = { { 0, #text, lead[2] } }
      for index, cell in ipairs(cells) do
        if index > 1 then text = text .. "   " end
        for _, part in ipairs(cell) do
          parts[#parts + 1] = { #text, #text + #part[1], part[2] }
          text = text .. part[1]
        end
        if index < #cells then
          text = text .. (" "):rep(math.max(0, widths[index - 1] - vim.fn.strdisplaywidth(plain(cell))))
        end
      end
      lines[#lines + 1] = text
      for _, part in ipairs(parts) do
        if part[3] then marks[#marks + 1] = { #lines - 1, part[1], part[2], part[3] } end
      end
    end
    for _, row in ipairs(rows) do
      if row.heading then
        if #lines > 0 then add("") end
        local names = { { { row.heading.title, "Title" } } }
        for _, name in ipairs(row.heading.columns) do
          names[#names + 1] = { { name, colors.MUTED } }
        end
        add_row({ "   " }, names)
      end
      row.line = #lines + 1
      local lead = row.current and { " ✓ ", "DiagnosticOk" }
        or row.icon and { " " .. row.icon[1] .. " ", row.icon[2] } or { "   " }
      local group = (row.folder or row.up) and "Directory" or row.entry.run and "Special" or nil
      local cells = { { { row.label, group } } }
      vim.list_extend(cells, row.cells)
      while #cells <= #widths do cells[#cells + 1] = {} end
      add_row(lead, cells)
    end
    if folder and folder.loading then
      add("   loading…", colors.MUTED)
    elseif #rows == 0 or (folder and #folder.entries == 0 and not problem) then
      add(query ~= "" and "   nothing matches" or "   empty", colors.MUTED)
    end
    vim.bo[buffer].modifiable = true
    vim.api.nvim_buf_set_lines(buffer, 0, -1, false, lines)
    vim.bo[buffer].modifiable = false
    vim.api.nvim_buf_clear_namespace(buffer, namespace, 0, -1)
    for _, mark in ipairs(marks) do
      vim.api.nvim_buf_set_extmark(buffer, namespace, mark[1], mark[2],
        { end_col = mark[3], hl_group = mark[4] })
    end
    -- Prefer the remembered row, then the entry in use, then the first one.
    local target, wanted = nil, selected[view_key()]
    for index, row in ipairs(rows) do
      if row.key == wanted then target = index end
    end
    if not target then
      for index, row in ipairs(rows) do
        if row.current then target = index break end
      end
    end
    target = target or (rows[1] and rows[1].up and rows[2] and 2) or 1
    placed = rows[target] and rows[target].line or 1
    vim.api.nvim_win_set_cursor(win, { placed, 0 })
    if target == 1 then show_top() end
    local footer = folder and "h back" or "l open"
    if folder and vim.iter(rows):any(function(row) return row.entry and row.entry.variants end) then
      footer = footer .. "   l " .. options.variants
    end
    for _, candidate in ipairs(options.remove and (folder and { folder } or folders) or {}) do
      if candidate.removable then
        footer = footer .. "   x " .. options.remove.label
        break
      end
    end
    vim.api.nvim_win_set_config(win, {
      title = " " .. options.title .. (folder and folder.parent and " / " .. folder.parent.label or "")
        .. (folder and " / " .. folder.label or "") .. " ",
      footer = prompt and " Enter choose   ↑/↓ move   Esc clear filter "
        or " Enter choose   " .. footer .. "   / filter   r reload   q close ",
      footer_pos = "left",
    })
  end

  local function remember()
    local row = cursor_row()
    -- ".." is only a deliberate choice when there is something else to choose.
    if row and not (row.up and #rows == 1) then selected[view_key()] = row.key end
  end

  local function close_prompt()
    local current = prompt
    prompt = nil
    if not current then return end
    vim.cmd("stopinsert")
    if vim.api.nvim_win_is_valid(current) then vim.api.nvim_win_close(current, true) end
    if vim.api.nvim_win_is_valid(win) then vim.api.nvim_set_current_win(win) end
  end

  local function settle(finish)
    if settled then return end
    close_prompt()
    settled = true
    close_window()
    finish()
  end

  local function enter(target)
    remember()
    if target and not target.parent then selected["\0"] = target.id end
    folder, query = target, ""
    close_prompt()
    render()
  end

  local function back()
    if query ~= "" then query = "" render() return end
    if folder then enter(folder.parent) end
  end

  local function move(step)
    if #rows == 0 then return end
    local line = vim.api.nvim_win_get_cursor(win)[1]
    if step == 0 and line == placed then return end
    -- Headings and messages cannot be selected: use the next row.
    local index = #rows
    for candidate, row in ipairs(rows) do
      if row.line >= line then
        index = candidate
        if row.line > line and step > 0 then step = step - 1 end
        break
      end
    end
    placed = rows[math.max(1, math.min(#rows, index + step))].line
    vim.api.nvim_win_set_cursor(win, { placed, 0 })
    if placed == rows[1].line then show_top() end
    remember()
  end

  local function choose(inside)
    move(0)
    local row = cursor_row()
    if not row then return end
    if row.up then back() return end
    if row.run and not inside then remember() row.run() return end
    if row.folder then enter(row.folder) return end
    if inside then
      -- Going in never accepts anything.
      if row.entry.variants then
        enter({ id = row.key, label = row.entry.label, entries = row.entry.variants,
          parent = row.parent, bar = row.parent.bar })
      end
      return
    end
    if row.entry.run then row.entry.run() return end
    settle(function() options.on_choose(row.entry.value) end)
  end

  local function map(target, mode, keys, action)
    for _, key in ipairs(keys) do
      vim.keymap.set(mode, key, action, { buffer = target, silent = true, nowait = true })
    end
  end

  local function filter()
    if prompt then return end
    local position = vim.api.nvim_win_get_config(win)
    local input = vim.api.nvim_create_buf(false, true)
    vim.bo[input].buftype = "nofile"
    vim.bo[input].bufhidden = "wipe"
    vim.bo[input].filetype = "phenix-tree-filter"
    vim.api.nvim_buf_set_lines(input, 0, -1, false, { query })
    prompt = vim.api.nvim_open_win(input, true, {
      relative = "win", win = win, row = -1, col = 3, width = math.max(10, width - 4), height = 1,
      style = "minimal", border = "none", zindex = (position.zindex or 300) + 1,
    })
    local function apply()
      local typed = vim.trim(vim.api.nvim_buf_get_lines(input, 0, 1, false)[1] or "")
      if typed == query then return end
      query = typed
      render()
    end
    -- TextChangedI waits until no more keys are pending, so a pasted or fast
    -- Enter comes first. Act on what was typed, not on the older list.
    map(input, { "i", "n" }, { "<CR>" }, function() apply() choose() end)
    map(input, { "i", "n" }, { "<Down>", "<C-n>", "<C-j>" }, function() apply() move(1) end)
    map(input, { "i", "n" }, { "<Up>", "<C-p>", "<C-k>" }, function() apply() move(-1) end)
    map(input, { "i", "n" }, { "<Esc>", "<C-c>" }, function() query = "" close_prompt() render() end)
    vim.api.nvim_create_autocmd({ "TextChanged", "TextChangedI" }, {
      buffer = input,
      callback = apply,
    })
    vim.api.nvim_create_autocmd("WinClosed", {
      pattern = tostring(prompt), once = true, callback = function() prompt = nil end,
    })
    render()
    vim.cmd("startinsert!")
  end

  map(buffer, "n", { "<CR>", "<2-LeftMouse>" }, function() choose() end)
  map(buffer, "n", { "l", "<Right>" }, function() choose(true) end)
  map(buffer, "n", { "h", "<Left>", "<BS>", "-" }, back)
  map(buffer, "n", { "j", "<Down>", "<C-n>" }, function() move(vim.v.count1) end)
  map(buffer, "n", { "k", "<Up>", "<C-p>" }, function() move(-vim.v.count1) end)
  map(buffer, "n", { "/", "i" }, filter)
  map(buffer, "n", { "r" }, function() if options.on_reload then options.on_reload(folder and folder.parent or folder) end end)
  map(buffer, "n", { "x" }, function()
    local row = cursor_row()
    local target = folder or row and row.folder
    if options.remove and target and target.removable then options.remove.run(target) end
  end)
  map(buffer, "n", { "q", "<Esc>", "<C-c>" }, function() settle(options.on_cancel) end)
  vim.api.nvim_create_autocmd("CursorMoved", {
    buffer = buffer, callback = function() if not settled then move(0) end end,
  })
  vim.api.nvim_create_autocmd("WinClosed", {
    pattern = tostring(win), once = true,
    callback = function() settle(options.on_cancel) end,
  })
  render()

  return {
    refresh = function() if not settled then render() end end,
    enter = function(id) if not settled then enter(find(id)) end end,
    choose = function(value) settle(function() options.on_choose(value) end) end,
    close = function() settle(options.on_cancel) end,
    valid = function() return not settled end,
  }
end

return M
