-- Every window that Phenix lays over the editor: menus, questions and lists.
--
-- The caller owns plain state and says how it looks (`draw`) and what the keys
-- do. The view owns the rest: size and place, which row is selected, the filter,
-- the hints, and that it ends exactly once. It knows nothing about chats.
--
--   local picked = {}
--   view.open({
--     title = "Fruit",
--     draw = function(self)
--       return { rows = { { { picked.pear and "✓ Pear" or "  Pear" }, key = "pear" } } }
--     end,
--     keys = {
--       { "<CR>", "pick", function(self, row) picked[row.key] = true; self.refresh() end },
--     },
--   })
--
-- A menu hears every key. What it has no use for does nothing, so neither a
-- mapping of the user nor a slip can edit, or swap the buffer, or act below it.
local capture = require("phenix_nvim.ui.keys")
local colors = require("phenix_nvim.ui.colors")
local rows_of = require("phenix_nvim.ui.rows")

local M = {}
local namespace = vim.api.nvim_create_namespace("phenix-view")
local selection = vim.api.nvim_create_namespace("phenix-view-selection")
local group = vim.api.nvim_create_augroup("phenix.view", { clear = true })

-- Milliseconds without a key after which the next one is meant for the view.
local QUIET = 300
-- How often changes from outside are drawn at most.
local INTERVAL = 100
local MIN_WIDTH = 24
-- Keys as they stand on a keyboard.
local HELP = { [false] = "?", [true] = "g?" }
local NAMES = { ["<CR>"] = "Enter", ["<Esc>"] = "Esc", ["<BS>"] = "Backspace", ["<Left>"] = "←", ["<Right>"] = "→",
  ["<Up>"] = "↑", ["<Down>"] = "↓", ["<Home>"] = "Home", ["<End>"] = "End" }
-- A window is not made wider than this only to show its keys.
local MAX_FOR_HINTS = 60

---@class phenix.view.Frame
---@field rows phenix.Row[] with a `key` if the cursor can select them
---@field bar? phenix.Chunk[] stays in place above the rows
---@field title? string instead of the title of the view
---@field page? string what these rows are; each page remembers its selected row
---@field start? string key of the row where a page starts, if the user selected none

---A key, its word for the footer if it deserves one, and what it does.
---@class phenix.view.Key
---@field [1] string|string[] the footer shows the first one
---@field [2]? string
---@field [3] fun(view: phenix.View, row: phenix.Row?, count: integer)
---@field when? fun(view: phenix.View, row: phenix.Row?): boolean whether the footer shows it now
---@field help? string|false longer than the word in the footer; false if another entry explains the key

---@class phenix.view.Options
---@field title string
---@field draw fun(view: phenix.View): phenix.view.Frame called for every change; only reads
---@field keys? phenix.view.Key[]
---@field filetype? string
---@field width? integer the widest row, if absent
---@field height? integer the number of rows, if absent; `math.huge` is the whole editor, also for `width`
---@field max_height? integer without `height`: it grows down to this many rows
---@field reading? boolean for text: the cursor moves, searches and copies as in any buffer
---@field modal? boolean false lets the user work in other windows meanwhile
---@field sudden? boolean it opens without the user having asked, so what they type now is not for it
---@field asked? boolean a sudden one that the user came for, so it listens at once
---@field tail? boolean start at the last row and stay there
---@field filter? boolean "/" filters; `draw` reads `view.query`
---@field digits? boolean the keys include 1 to 9, which count otherwise
---@field leave? string what closing means, if it is more than that
---@field on_close? fun() the user or anybody else closed it, except with `finish`
---@field on_resize? fun(view: phenix.View)
---@field every? integer also refresh after so many milliseconds
---@field subscribe? fun(changed: fun()): fun()? call `changed` for what happens outside; returns how to stop

---@class phenix.View
---@field buffer integer
---@field win integer
---@field query string
---@field filtering boolean
---@field refresh fun() draw again, now
---@field valid fun(): boolean
---@field close fun() as the user does
---@field finish fun(after?: fun()) close with a result: `on_close` is not called
---@field select fun(key: string)
---@field selected fun(): phenix.Row?
---@field set_query fun(query: string)
---@field reset_query fun() end the filter without drawing, before the rows change
---@field remember fun(page: string, key: string) select a row of a page that does not show now
---@field width fun(): integer for text

local stack = {}
local restoring

---Closing a view enters the window before it again. That is not a choice of the user.
function M.restoring_focus(win)
  return restoring == win
end

---The user's own border. Nil leaves it to 'winborder'. A title needs one, so
---there is one also if the user has set none.
function M.border()
  local own = vim.fn.exists("&winborder") == 1 and vim.o.winborder or ""
  if own == "" or own == "none" then return "single" end
end

-- Above the floats of plugins, which may have raised theirs.
local function layer()
  local highest = 299
  for _, win in ipairs(vim.api.nvim_list_wins()) do
    local ok, config = pcall(vim.api.nvim_win_get_config, win)
    if ok and config.relative ~= "" and type(config.zindex) == "number" then
      highest = math.max(highest, config.zindex)
    end
  end
  return highest + 1
end

local function top()
  for _, view in ipairs(vim.list_slice(stack)) do
    -- An autocommand can close a window without telling anybody.
    if not view.valid() then view.close() end
  end
  return stack[#stack]
end

local function in_command_window()
  return vim.fn.getcmdwintype() ~= ""
end

local function now() return vim.uv.now() end

local function escape(text) return (text:gsub("%%", "%%%%")) end

---The view that has the cursor.
local function current()
  local win = vim.api.nvim_get_current_win()
  for _, view in ipairs(stack) do
    if view.win == win and view.valid() then return view end
  end
end

-- Text pasted into a view is for its filter. Neovim would try to edit the buffer.
local function accept_paste()
  if M.pasting then return end
  M.pasting = true
  local paste = vim.paste
  vim.paste = function(lines, phase)
    local view = vim.api.nvim_get_mode().mode:sub(1, 1) ~= "c" and current()
    if not view then return paste(lines, phase) end
    if view.filtering then view.set_query(view.query .. table.concat(lines, " ")) end
    return true
  end
end

---@param options phenix.view.Options
---@return phenix.View
function M.open(options)
  local origin, mode = vim.api.nvim_get_current_win(), vim.api.nvim_get_mode().mode
  local kind, cursor = mode:sub(1, 1), vim.api.nvim_win_get_cursor(origin)
  local modal = options.modal ~= false and not options.reading
  local view = { query = "", filtering = false }
  -- Where the cursor goes at the end, and whether the user was writing there.
  view.back = { win = origin, cursor = kind == "i" and cursor or nil, writing = kind == "i" or kind == "t",
    at_end = kind == "i" and cursor[2] >= #vim.api.nvim_get_current_line() }
  local rows, placed, page = {}, nil, nil
  -- The row that the user selected, by page.
  local selected = {}
  local size = { width = 0, height = 0 }
  local count, deaf, all_deaf, last = 0, 0, false, nil
  local closed, waiting = false, false
  local stop, timer, shown
  local actions, ordered = {}, {}

  local function room()
    return math.max(1, vim.o.columns - 4), math.max(1, vim.o.lines - vim.o.cmdheight - 4)
  end

  function view.valid()
    return not closed and vim.api.nvim_win_is_valid(view.win)
  end

  function view.width()
    local columns = room()
    return math.min(columns, options.width or columns)
  end

  local function shut(after)
    if closed then return end
    closed = true
    if stop then stop() end
    if timer then timer:stop(); timer:close() end
    for index, other in ipairs(stack) do
      if other == view then table.remove(stack, index) break end
    end
    local back = view.back
    for _, other in ipairs(stack) do
      if other.back.win == view.win then other.back = back end
    end
    local function close_window()
      if not vim.api.nvim_win_is_valid(view.win) then return end
      local focused = vim.api.nvim_get_current_win() == view.win
      local before = restoring
      restoring = back.win
      pcall(vim.api.nvim_win_close, view.win, true)
      -- Only a view that had the cursor gives it back.
      if focused and vim.api.nvim_win_is_valid(back.win) then
        pcall(vim.api.nvim_set_current_win, back.win)
        if back.writing and vim.api.nvim_get_current_win() == back.win then
          if back.cursor then pcall(vim.api.nvim_win_set_cursor, back.win, back.cursor) end
          -- What follows may open another view, which would get the insert mode.
          vim.schedule(function()
            if vim.api.nvim_get_current_win() == back.win and vim.api.nvim_get_mode().mode:find("^nt?$") then
              vim.cmd.startinsert({ bang = back.at_end })
            end
          end)
        end
      end
      restoring = before
    end
    if in_command_window() then
      vim.api.nvim_create_autocmd("CmdwinLeave", { once = true, callback = vim.schedule_wrap(close_window) })
    else
      close_window()
    end
    if after then after() end
  end

  function view.finish(after) shut(after) end
  function view.close() shut(options.on_close) end

  -- The selected row ---------------------------------------------------------

  local function row_at(line)
    local row = rows[line]
    return row and row.key ~= nil and row or nil
  end

  local function line() return vim.api.nvim_win_get_cursor(view.win)[1] end

  -- The closest row that can be selected, looking in the given direction first.
  local function near(from, step)
    from = math.max(1, math.min(#rows, from))
    for _, direction in ipairs({ step, -step }) do
      local at = from
      while rows[at] do
        if row_at(at) then return at end
        at = at + direction
      end
    end
  end

  local function place(at)
    vim.api.nvim_buf_clear_namespace(view.buffer, selection, 0, -1)
    if not at then return end
    placed = at
    -- 'cursorline' gives way to rows with a background of their own.
    vim.api.nvim_buf_set_extmark(view.buffer, selection, at - 1, 0, { line_hl_group = colors.SELECTED, priority = 200 })
    local cursor = vim.api.nvim_win_get_cursor(view.win)
    local column = options.reading and cursor[2] or 0
    if cursor[1] ~= at or cursor[2] ~= column then
      vim.api.nvim_win_set_cursor(view.win, { at, column })
    end
    -- Show the heading above the first row, too.
    if near(1, 1) == at then
      vim.api.nvim_win_call(view.win, function()
        if vim.fn.line("w0") > 1 then vim.fn.winrestview({ topline = 1 }) end
      end)
    end
  end

  -- The cursor can also move by the mouse wheel, a search or a plugin.
  local function follow()
    local at = line()
    if at == placed then return end
    local target = near(at, placed and at < placed and -1 or 1)
    place(target)
    if target and page then selected[page] = rows[target].key end
  end

  local function move(step)
    follow()
    local at = placed
    if not at then return end
    for _ = 1, math.abs(step) do
      local candidate = at + (step > 0 and 1 or -1)
      while rows[candidate] and not row_at(candidate) do candidate = candidate + (step > 0 and 1 or -1) end
      if not rows[candidate] then break end
      at = candidate
    end
    place(at)
    if page then selected[page] = rows[at].key end
  end

  function view.selected()
    follow()
    return placed and row_at(placed) or nil
  end

  function view.select(key)
    for at, row in ipairs(rows) do
      if row.key == key then
        place(at)
        if page then selected[page] = key end
        return
      end
    end
    if page then selected[page] = key end
  end

  function view.remember(of, key) selected[of] = key end

  -- The frame ----------------------------------------------------------------

  ---@return phenix.Chunk[]|string hints, integer wanted how wide all of them are
  local function footer(width)
    local row = placed and row_at(placed) or nil
    local hints, used, wanted = {}, 1, 1
    local function add(key, word)
      local cells = vim.fn.strdisplaywidth(key .. word) + 4
      if used + cells > width then return end
      used = used + cells
      vim.list_extend(hints, { { " " .. key .. " ", "Special" }, { word .. "  ", colors.MUTED } })
    end
    if view.filtering then
      add("Enter", actions["<CR>"] and actions["<CR>"][2] or "keep")
      add("↑↓", "move")
      add("Esc", "clear filter")
    else
      local first, last = {}, { { "q", options.leave or "close" } }
      if options.filter and #rows > 9 then table.insert(last, 1, { "/", "filter" }) end
      for _, key in ipairs(ordered) do
        if key[2] and (key.when == nil or key.when(view, row)) then
          local lhs = type(key[1]) == "table" and key[1][1] or key[1]
          first[#first + 1] = { NAMES[lhs] or lhs, key[2] }
        end
      end
      local function total(list)
        local cells = 1
        for _, hint in ipairs(list) do cells = cells + vim.fn.strdisplaywidth(hint[1] .. hint[2]) + 4 end
        return cells
      end
      wanted = total(first) + total(last) - 1
      if wanted > width then table.insert(last, 1, { HELP[options.reading or false], "keys" }) end
      -- The last ones matter more: how to leave, and how to see the others.
      while #first > 0 and total(first) + total(last) - 1 > width do table.remove(first) end
      for _, hint in ipairs(vim.list_extend(first, last)) do add(hint[1], hint[2]) end
    end
    return #hints > 0 and hints or "", wanted
  end

  local function arrange(frame)
    local columns, lines = room()
    local bar = frame.bar and #frame.bar > 0 and 1 or 0
    local width, height = options.width, options.height
    if not width then
      width = math.max(MIN_WIDTH, size.width, vim.fn.strdisplaywidth(frame.title or options.title) + 4)
      for _, row in ipairs(rows) do width = math.max(width, rows_of.width(row) + 1) end
      width = math.max(width, math.min(MAX_FOR_HINTS, (select(2, footer(math.huge)))))
    end
    -- It grows with its rows and never shrinks, or it would jump while filtering.
    if not height then height = math.max(1, size.height, #rows + bar) end
    if options.max_height then height = math.min(height, options.max_height) end
    size.width, size.height = width, height
    local tallest = math.min(options.max_height or height, lines)
    width, height = math.min(width, columns), math.min(height, lines)
    local config = {
      relative = "editor",
      width = width,
      height = height,
      row = math.max(0, math.floor((vim.o.lines - vim.o.cmdheight - tallest - 2) / 2)),
      col = math.max(0, math.floor((vim.o.columns - width - 2) / 2)),
      title = " " .. rows_of.truncate(frame.title or options.title, math.max(1, width - 2)) .. " ",
      title_pos = "left",
      footer = footer(width),
      footer_pos = "left",
    }
    if not vim.deep_equal(config, shown) then
      shown = config
      vim.api.nvim_win_set_config(view.win, config)
    end
  end

  local function write(new)
    -- Most of a long list stays the same.
    local before, first = rows, 1
    while before[first] and new[first] and vim.deep_equal(before[first], new[first]) do first = first + 1 end
    rows = new
    if first > math.max(#before, #new) and #before > 0 then return end
    local changed = vim.list_slice(new, first)
    vim.bo[view.buffer].modifiable = true
    vim.api.nvim_buf_clear_namespace(view.buffer, namespace, first - 1, -1)
    vim.api.nvim_buf_set_lines(view.buffer, first - 1, -1, false, vim.tbl_map(rows_of.line, changed))
    vim.bo[view.buffer].modifiable = false
    rows_of.highlight(view.buffer, namespace, first - 1, changed)
  end

  local function draw()
    if placed then follow() end
    local frame = options.draw(view)
    local old = placed and rows[placed] or nil
    local tail = options.tail and (placed == nil or line() >= #rows)
    local at = placed and line() or 1
    local new_page = (frame.page or "") ~= page
    page = frame.page or ""
    write(frame.rows)
    local bar = view.filtering and { { "/", "Special" }, { view.query }, { "▏", "Special" } }
      or view.query ~= "" and { { "/" .. view.query, "Special" } } or frame.bar or {}
    arrange({ title = frame.title, bar = bar })
    local value = #bar == 0 and "" or " " .. table.concat(vim.tbl_map(function(part)
      return part[1] == "" and "" or "%#" .. (part[2] or "Normal") .. "#" .. escape(part[1])
    end, bar))
    if shown.height < 2 then value = "" end
    if vim.wo[view.win].winbar ~= value then vim.wo[view.win].winbar = value end

    local wanted = selected[page] or not new_page and options.reading and old and old.key or nil
    local target
    for _, key in ipairs({ wanted or false, frame.start or false }) do
      if key and not target then
        for index, row in ipairs(rows) do
          if row.key == key then target = index break end
        end
      end
    end
    if tail then target = near(#rows, -1) end
    placed = nil
    place(target or near(new_page and 1 or at, 1))
    arrange({ title = frame.title, bar = bar })
  end

  function view.refresh()
    if not view.valid() then return view.close() end
    local ok, problem = xpcall(draw, debug.traceback)
    if not ok then
      -- A window that cannot be drawn must not stay and hold the keys.
      view.close()
      vim.notify("This window had to close: " .. problem, vim.log.levels.ERROR, { title = "Phenix" })
    end
  end

  local function changed()
    if waiting or closed then return end
    waiting = true
    vim.defer_fn(function()
      waiting = false
      view.refresh()
    end, INTERVAL)
  end

  -- Keys ---------------------------------------------------------------------

  function view.set_query(query)
    query = query:gsub("%c", " ")
    if query == view.query then return end
    view.query = query
    view.refresh()
  end

  function view.reset_query()
    view.query, view.filtering = "", false
  end

  local function run(action)
    local times = math.max(1, count)
    count = 0
    local ok, problem = xpcall(action[3], debug.traceback, view, view.selected(), times)
    if not ok then vim.notify(problem, vim.log.levels.ERROR, { title = "Phenix" }) end
  end

  local function half() return math.max(1, math.floor(vim.api.nvim_win_get_height(view.win) / 2)) end

  local function help()
    local listed, widest = {}, 0
    for _, key in ipairs(ordered) do
      local words = key.help == nil and key[2] or key.help
      if words then
        local names = table.concat(vim.tbl_map(function(lhs) return NAMES[lhs] or lhs end,
          type(key[1]) == "table" and key[1] or { key[1] }), "  ")
        listed[#listed + 1] = { names, words }
        widest = math.max(widest, vim.fn.strdisplaywidth(names))
      end
    end
    M.open({ title = "Keys", draw = function()
      return { rows = vim.tbl_map(function(entry)
        return { { "  " .. entry[1] .. (" "):rep(widest - vim.fn.strdisplaywidth(entry[1])), "Special" },
          { "   " .. entry[2] .. " " } }
      end, listed) }
    end })
  end

  -- Calm keys are harmless, so they work whatever came before them.
  local own = {
    { { "j", "<Down>", "<C-n>", "<C-j>" }, nil, function(_, _, times) move(times) end, help = "next", calm = true },
    { { "k", "<Up>", "<C-p>", "<C-k>" }, nil, function(_, _, times) move(-times) end, help = "previous", calm = true },
    { { "<C-d>", "<C-f>", "<PageDown>" }, nil, function(_, _, times) move(times * half()) end, calm = true },
    { { "<C-u>", "<C-b>", "<PageUp>" }, nil, function(_, _, times) move(-times * half()) end, calm = true },
    { { "g", "<Home>" }, nil, function() move(-#rows) end, help = "first", calm = true },
    { { "G", "<End>" }, nil, function() move(#rows) end, help = "last", calm = true },
  }
  local leave = {
    { HELP[options.reading or false], nil, help, help = "these keys" },
    { { "<Esc>", "<C-c>" }, nil, function() view.close() end, help = options.leave or "close", calm = true },
    { "q", nil, function() view.close() end, help = options.leave or "close" },
  }
  if options.filter then
    table.insert(leave, 1, { { "/" }, nil, function() view.filtering = true; view.refresh() end, help = "filter" })
  end

  local function learn(list)
    for _, key in ipairs(list) do
      ordered[#ordered + 1] = key
      for _, lhs in ipairs(type(key[1]) == "table" and key[1] or { key[1] }) do
        actions[capture.normal(lhs)] = actions[capture.normal(lhs)] or key
      end
    end
  end
  learn(options.keys or {})
  learn(options.reading and leave or vim.list_extend(own, leave))

  local function click(double)
    local mouse = vim.fn.getmousepos()
    if mouse.winid ~= view.win then
      view.close()
    elseif mouse.line > 0 then
      -- Beside the rows, as on the border, a click means nothing.
      if not row_at(mouse.line) then return end
      view.select(rows[mouse.line].key)
      if double and actions["<CR>"] then run(actions["<CR>"]) end
    end
  end

  local TYPED = { ["<Space>"] = " ", ["<lt>"] = "<", ["<Bar>"] = "|", ["<Bslash>"] = "\\" }
  local function filter_key(key)
    if key == "<Esc>" or key == "<C-C>" then
      view.reset_query()
      view.refresh()
    elseif key == "<CR>" then
      if actions["<CR>"] then run(actions["<CR>"]) end
    elseif key == "<BS>" or key == "<C-H>" then
      view.set_query(vim.fn.strcharpart(view.query, 0, vim.fn.strchars(view.query) - 1))
    elseif key == "<C-W>" then
      view.set_query((view.query:gsub("%S*%s*$", "")))
    elseif key == "<C-U>" then
      view.set_query("")
    elseif key == "<Down>" or key == "<C-N>" or key == "<C-J>" then
      move(1)
    elseif key == "<Up>" or key == "<C-P>" or key == "<C-K>" then
      move(-1)
    else
      local text = TYPED[key] or vim.fn.strchars(key) == 1 and key
      if text then view.set_query(view.query .. text) end
    end
  end

  ---@param key string as `keytrans` names it
  local function press(key)
    if not view.valid() then return end
    key = key == "<kEnter>" and "<CR>" or key:match("^<k(%d)>$") or key
    local time = now()
    local heard, previous = time >= deaf, last
    last = key
    if not heard then deaf = time + QUIET end
    if not heard and all_deaf then return end
    all_deaf = false
    if key == "<LeftMouse>" or key == "<2-LeftMouse>" then
      if modal then return click(key == "<2-LeftMouse>") end
      local mouse = vim.fn.getmousepos()
      if mouse.winid == view.win then return click(key == "<2-LeftMouse>") end
      if vim.api.nvim_win_is_valid(mouse.winid) then vim.api.nvim_set_current_win(mouse.winid) end
      return
    end
    if view.filtering then return filter_key(key) end
    local action = actions[key]
    if not options.digits and key:find("^%d$") and (key ~= "0" or count > 0) then
      count = math.min(count * 10 + tonumber(key), 9999)
    elseif action and (heard or action.calm) then
      -- "gg" is complete, but "g" alone also begins commands that are not for here.
      if key == "g" then deaf = previous == "g" and 0 or time + QUIET end
      run(action)
    elseif key == ":" then
      vim.api.nvim_feedkeys(":", "ni", false)
    elseif key == "<C-W>" and not modal then
      vim.api.nvim_feedkeys(vim.keycode("<C-w>"), "ni", false)
    elseif not action then
      -- It belongs to something else, and so does what follows at once:
      -- <leader>px must not press "x" here.
      count, deaf = 0, time + QUIET
    end
  end

  -- The window ---------------------------------------------------------------

  if kind == "i" or kind == "t" or kind == "R" then
    vim.cmd.stopinsert()
  elseif mode:find("^[vV\22sS\19]") then
    vim.cmd.normal({ "\27", bang = true })
  end
  view.buffer = vim.api.nvim_create_buf(false, true)
  vim.bo[view.buffer].bufhidden = "wipe"
  vim.bo[view.buffer].swapfile = false
  vim.bo[view.buffer].undolevels = -1
  view.win = vim.api.nvim_open_win(view.buffer, true, {
    relative = "editor", style = "minimal", border = M.border(), zindex = layer(),
    width = MIN_WIDTH, height = 1, row = 0, col = 0,
  })
  vim.bo[view.buffer].filetype = options.filetype or "phenix-view"
  vim.bo[view.buffer].modifiable = false
  for name, value in pairs({ wrap = false, cursorline = false, winfixbuf = true, foldenable = false, list = false,
    spell = false, number = false, relativenumber = false, sidescrolloff = 0 }) do
    vim.wo[view.win][0][name] = value
  end
  stack[#stack + 1] = view
  view.modal, view.sudden, view.tab = modal, options.sudden, vim.api.nvim_win_get_tabpage(view.win)
  accept_paste()
  if options.reading then
    local named = {}
    for lhs in pairs(actions) do named[#named + 1] = lhs end
    capture.reading(view.buffer, named, press)
  else
    capture.capture(view.buffer, press)
  end
  if options.sudden and not options.asked then deaf, all_deaf = now() + QUIET, true end

  vim.api.nvim_create_autocmd("CursorMoved", { group = group, buffer = view.buffer, callback = function()
    if view.valid() then view.refresh_selection() end
  end })
  vim.api.nvim_create_autocmd("WinClosed", { group = group, pattern = tostring(view.win), once = true,
    callback = function() view.close() end })
  function view.refresh_selection()
    follow()
    if shown then
      local hints = footer(shown.width)
      if not vim.deep_equal(hints, shown.footer) then
        shown.footer = hints
        vim.api.nvim_win_set_config(view.win, { footer = hints, footer_pos = "left" })
      end
    end
  end

  function view.resized()
    if options.on_resize then options.on_resize(view) end
    view.refresh()
  end

  view.refresh()
  if view.valid() then
    if options.subscribe then stop = options.subscribe(changed) end
    if options.every then
      timer = assert(vim.uv.new_timer())
      timer:start(options.every, options.every, vim.schedule_wrap(view.refresh))
    end
  end
  return view
end

-- Other scripts than ASCII have no mapping, so the filter takes them here.
vim.on_key(function(key, typed)
  -- They differ if a mapping took it.
  if not typed or key ~= typed or #typed < 2 or typed:byte() < 0xC2 or #stack == 0 then return end
  local view = current()
  if view and view.filtering and vim.fn.strchars(typed) == 1 and not vim.fn.strtrans(typed):find("^[<^]") then
    vim.schedule(function() if view.valid() and view.filtering then view.set_query(view.query .. typed) end end)
    return ""
  end
end, namespace)

vim.api.nvim_create_autocmd("VimResized", { group = group, callback = function()
  for _, view in ipairs(vim.list_slice(stack)) do
    if view.valid() then view.resized() end
  end
end })

-- A menu that waits keeps the cursor, whoever moved it to a window below.
vim.api.nvim_create_autocmd("WinEnter", { group = group, callback = function()
  local view = top()
  if not view or not view.modal then return end
  vim.schedule(function()
    local win = vim.api.nvim_get_current_win()
    if top() ~= view or win == view.win or in_command_window()
      or vim.api.nvim_get_current_tabpage() ~= view.tab then return end
    -- A prompt that lies above may have it.
    local below = vim.api.nvim_win_get_config(view.win).zindex
    if (vim.api.nvim_win_get_config(win).zindex or 0) > below then return end
    vim.api.nvim_set_current_win(view.win)
  end)
end })

-- Questions that come by themselves ------------------------------------------

local last_key = 0
vim.on_key(function(_, typed)
  if typed and typed ~= "" then last_key = vim.uv.now() end
end, vim.api.nvim_create_namespace("phenix-view-typing"))

-- What the user reads now must not be covered, or the answer goes to the wrong question.
local function occupied()
  top()
  return vim.iter(stack):any(function(view) return view.modal or view.sudden end)
end

---Call this when the user neither types, nor is in the middle of a command, nor
---has a menu or another sudden question.
---@return fun() cancel
function M.when_free(callback)
  local cancelled = false
  local function try()
    if cancelled then return end
    local mode = vim.api.nvim_get_mode()
    local busy = mode.blocking or mode.mode:find("^[cr!]") or mode.mode:find("^no") or in_command_window()
    if busy or occupied() or vim.uv.now() - last_key < 2 * QUIET then
      vim.defer_fn(try, INTERVAL)
    else
      callback()
    end
  end
  vim.uv.update_time()
  try()
  return function() cancelled = true end
end

return M
