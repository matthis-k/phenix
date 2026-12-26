local agents_view = require("phenix_nvim.transcript.agents")
local disclosure = require("phenix_nvim.disclosure")
local image = require("phenix_nvim.image")
local pictures = require("phenix_nvim.pictures")
local reference = require("phenix_nvim.reference")
local rows = require("phenix_nvim.transcript.rows")
local tool_view = require("phenix_nvim.transcript.tool_view")
require("phenix_nvim.transcript.theme")
require("phenix_nvim.transcript.views")

local M = {}
local namespace = vim.api.nvim_create_namespace("phenix-transcript")
local style_namespace = vim.api.nvim_create_namespace("phenix-transcript-style")
local reference_namespace = vim.api.nvim_create_namespace("phenix-transcript-references")
local queue_namespace = vim.api.nvim_create_namespace("phenix-transcript-queue")
local flash_namespace = vim.api.nvim_create_namespace("phenix-transcript-flash")
local PICTURE_ROWS = 16
local group = vim.api.nvim_create_augroup("phenix-transcript-view", { clear = true })
local default_key = {}
local stores = setmetatable({}, { __mode = "k" })
local next_buffer_id = 0
local window_keys = {}

local function view_key(key)
  return key or default_key
end

local function store(key)
  key = view_key(key)
  local value = stores[key]
  if value == nil then
    value = {
      key = key,
      buffer = nil,
      name = nil,
      marks = {},
      attached_windows = {},
      disclosure = disclosure.new(),
      tool_modes = {},
      -- The rows of the tool calls and agents that are in the buffer.
      rows = {},
      ---@type table<string, phenix.Agent> what the session started, by session
      agents = {},
      last_projection = nil,
      -- References in the draft of this chat, shown like sent ones.
      draft_references = {},
      references_scheduled = false,
      markdown_scheduled = false,
      queued = {},
    }
    stores[key] = value
  end
  return value
end

function M.default_key()
  return default_key
end

local function inspect(value)
  if value == nil then
    return nil
  end
  if type(value) == "string" then
    return value
  end
  return vim.inspect(value)
end

local function text_lines(text)
  local lines = vim.split(tostring(text or ""), "\n", { plain = true })
  return #lines > 0 and lines or { "" }
end

local function append(lines, values)
  for _, value in ipairs(values) do
    table.insert(lines, value)
  end
end

local function author(node)
  if node.origin ~= nil then
    return "From " .. (node.origin.name or "another session")
  end
  return node.role == "user" and "You" or "Assistant"
end

---@class phenix.Definition
---@field line string
---@field target? phenix.Reference
---@field picture? table

-- What a prompt refers to stands above its text: first the pictures, then the
-- quotes and places. So a marker in the text names something already seen.
---@return phenix.Definition[]
local function definitions(node)
  local _, references = reference.parse(node.text)
  local pictures_first, others, numbered = {}, {}, {}
  for _, target in ipairs(references) do
    local entry = { line = reference.marker(target) .. " " .. reference.label(target), target = target }
    if target.kind == "image" and (node.images or {})[target.image] ~= nil then
      numbered[target.image] = entry
    else
      table.insert(others, entry)
    end
  end
  for index, picture in ipairs(node.images or {}) do
    -- Other clients send pictures without a name.
    local entry = numbered[index] or { line = string.format("%s · %s",
      (picture.mime_type:gsub("^image/", ""):upper()), image.size_label(#picture.data * 3 / 4)) }
    entry.picture = picture
    table.insert(pictures_first, entry)
  end
  return vim.list_extend(pictures_first, others)
end

-- How many lines of a message come before what was said.
local function heading_lines(node)
  if node.kind ~= "message" or node.continued then
    return 0
  end
  local defined = node.role == "user" and #definitions(node) or 0
  return 2 + defined + (defined > 0 and 1 or 0)
end

local function user_lines(node)
  local body = reference.parse(node.text)
  local lines = { author(node), "" }
  local defined = definitions(node)
  for _, entry in ipairs(defined) do
    table.insert(lines, entry.line)
  end
  if #defined > 0 and body ~= "" then
    table.insert(lines, "")
  end
  if body ~= "" or #defined == 0 then
    append(lines, text_lines(body))
  end
  table.insert(lines, "")
  return lines
end

-- Tool calls and the work with agents are lines that open.
local function opens(node)
  return node ~= nil and (node.kind == "tool" or node.kind == "agents")
end

-- The line that opens right before (-1) or after (1) this one.
local function beside(view, node, step)
  local projection = view.last_projection
  local order = projection and projection.order or {}
  for index = #order, 1, -1 do
    if order[index] == node.id then
      local other = projection.nodes[order[index + step]]
      return opens(other) and other or nil
    end
  end
  return nil
end

local function lines_for(view, node)
  if node.kind == "message" and node.role == "user" then
    return user_lines(node)
  end
  if node.kind == "message" then
    local lines = node.continued and {} or { author(node), "" }
    append(lines, text_lines((node.text:gsub("%s+$", ""))))
    table.insert(lines, "")
    return lines
  end
  if opens(node) then
    local width = 80
    for win in pairs(view.attached_windows) do
      if vim.api.nvim_win_is_valid(win) then
        width = vim.api.nvim_win_get_width(win)
        break
      end
    end
    local shown = node.kind == "tool" and tool_view.rows(node, view.tool_modes[node.id], width)
      or agents_view.rows(node, view.last_projection, view.agents, view.tool_modes, width)
    view.rows[node.id] = shown
    local lines = vim.tbl_map(rows.line, shown)
    -- Lines that follow each other are one block.
    if not beside(view, node, 1) then
      table.insert(lines, "")
    end
    return lines
  end
  if node.kind == "thinking" then
    local label = "Thinking"
    if not disclosure.is_open(view.disclosure, node.id) then
      return { label .. " · <CR> to expand", "" }
    end
    local lines = { label }
    append(lines, text_lines(node.text))
    table.insert(lines, "")
    return lines
  end
  if node.kind == "execution" then
    local label = node.message or node.state or "running"
    if type(node.fraction) == "number" and node.fraction >= 0 and node.fraction <= 1 then
      local length = 16
      local filled = math.floor(node.fraction * length + 0.5)
      local bar = string.rep("━", filled) .. string.rep("─", length - filled)
      label = string.format("%s  %s  %.0f%%", label, bar, node.fraction * 100)
    end
    return { "· " .. label, "" }
  end
  if node.kind == "diagnostic" then
    local prefix = node.severity and (string.upper(node.severity) .. " · ") or ""
    local lines = text_lines(prefix .. tostring(node.message or node.code or "diagnostic"))
    table.insert(lines, "")
    return lines
  end
  if node.kind == "review" then
    local review = node.review or {}
    local state = review.state and review.state.kind or "Pending"
    return { "Review · " .. tostring(state), "" }
  end
  return { vim.inspect(node), "" }
end

local function buffer_name()
  next_buffer_id = next_buffer_id + 1
  if next_buffer_id == 1 then
    return "phenix://transcript"
  end
  return "phenix://transcript/" .. tostring(next_buffer_id)
end

function M.ensure(key)
  local view = store(key)
  if view.buffer ~= nil and vim.api.nvim_buf_is_valid(view.buffer) then
    return view.buffer
  end
  view.buffer = vim.api.nvim_create_buf(false, true)
  vim.bo[view.buffer].buftype = "nofile"
  vim.bo[view.buffer].bufhidden = "hide"
  vim.bo[view.buffer].modifiable = false
  vim.bo[view.buffer].swapfile = false
  vim.bo[view.buffer].filetype = "markdown"
  vim.bo[view.buffer].undolevels = -1
  view.name = view.name or buffer_name()
  vim.api.nvim_buf_set_name(view.buffer, view.name)
  vim.api.nvim_create_autocmd({ "CursorMoved", "WinEnter", "WinLeave" }, {
    group = group,
    buf = view.buffer,
    callback = function(args)
      M.point_at(key, args.event ~= "WinLeave" and M.link(vim.api.nvim_get_current_win()) or nil)
    end,
  })
  view.marks = {}
  view.attached_windows = {}
  if view.last_projection ~= nil and type(M.render_projection) == "function" then
    M.render_projection(view.last_projection, key)
  end
  return view.buffer
end

local function valid_window(win, key)
  return win ~= nil
    and vim.api.nvim_win_is_valid(win)
    and vim.api.nvim_win_get_buf(win) == M.ensure(key)
end

local function last_character_column(line)
  if line == "" then
    return 0
  end
  local characters = vim.str_utfindex(line, "utf-32")
  return vim.str_byteindex(line, "utf-32", math.max(characters - 1, 0))
end

local function tail_cursor(target)
  local last = math.max(vim.api.nvim_buf_line_count(target), 1)
  local line = vim.api.nvim_buf_get_lines(target, last - 1, last, false)[1] or ""
  return { last, last_character_column(line) }
end

local function tail_visible(win, key)
  local target = M.ensure(key)
  local last, column = unpack(tail_cursor(target))
  local ok, position = pcall(vim.fn.screenpos, win, last, column + 1)
  return ok and type(position) == "table" and tonumber(position.row or 0) > 0
end

local function update_follow_tail(win)
  local key = window_keys[win]
  if key == nil then
    return
  end
  local view = stores[key]
  local state = view and view.attached_windows[win] or nil
  if state == nil then
    window_keys[win] = nil
    return
  end
  if not valid_window(win, key) then
    view.attached_windows[win] = nil
    window_keys[win] = nil
    return
  end
  -- After more output the cursor is on the last character, but the window scrolls
  -- there only with the next redraw. Scrolling away takes the cursor along.
  state.follow_tail = tail_visible(win, key)
    or vim.deep_equal(vim.api.nvim_win_get_cursor(win), tail_cursor(M.ensure(key)))
end

local function scroll_to_tail(key)
  local view = store(key)
  local target = M.ensure(key)
  local tail = tail_cursor(target)
  for win, state in pairs(view.attached_windows) do
    if valid_window(win, key) then
      if state.follow_tail then
        pcall(vim.api.nvim_win_set_cursor, win, tail)
      end
    else
      view.attached_windows[win] = nil
      window_keys[win] = nil
    end
  end
end

function M.attach_window(key, win)
  if win == nil then
    win = key
    key = nil
  end
  local resolved = view_key(key)
  local view = store(resolved)
  if not valid_window(win, resolved) then
    return
  end
  if view.attached_windows[win] == nil then
    view.attached_windows[win] = { follow_tail = true }
  end
  window_keys[win] = resolved
  vim.wo[win].wrap = true
  vim.wo[win].linebreak = true
  vim.wo[win].breakindent = true
  vim.wo[win].number = false
  vim.wo[win].relativenumber = false
  vim.wo[win].signcolumn = "no"
  vim.wo[win].foldcolumn = "0"
  vim.wo[win].cursorline = false
  vim.wo[win].winfixwidth = true
  vim.wo[win].conceallevel = 2
  vim.wo[win].scrolloff = 0
  if vim.fn.exists("+smoothscroll") == 1 then
    vim.wo[win].smoothscroll = true
  end
  local width = vim.api.nvim_win_get_width(win)
  if view.width ~= width then
    -- The lines of a tool call fill the window that they were drawn for, or 80
    -- cells while the chat was hidden.
    view.width = width
    pictures.fit(M.ensure(resolved), width)
    for node_id in pairs(view.marks) do
      local node = view.last_projection.nodes[node_id]
      if opens(node) then
        M.render_node(node, resolved)
      end
    end
  end
  for mode, description in pairs({
    n = "Open or close a step, follow a reference, or refer to this paragraph",
    x = "Refer to the selection in the prompt",
  }) do
    vim.keymap.set(mode, "<CR>", function()
      require("phenix_nvim.actions").transcript_enter()
    end, { buf = M.ensure(resolved), silent = true, desc = description })
  end
  vim.keymap.set("n", "gd", function()
    require("phenix_nvim.actions").follow_transcript()
  end, { buf = M.ensure(resolved), silent = true, desc = "Go to what the reference under the cursor points to" })
  for key, mode in pairs({ ["1"] = "compact", ["2"] = "human", ["3"] = "protocol" }) do
    vim.keymap.set("n", key, function()
      M.set_tool_mode(vim.api.nvim_get_current_win(), nil, mode)
    end, {
      buf = M.ensure(resolved),
      silent = true,
      desc = "Phenix tool view: " .. mode,
    })
  end
  update_follow_tail(win)
end

function M.detach_window(win)
  local key = window_keys[win]
  if key == nil then
    return
  end
  local view = stores[key]
  if view ~= nil then
    view.attached_windows[win] = nil
  end
  window_keys[win] = nil
end

function M.set_follow_tail(enabled, win, key)
  win = win or vim.api.nvim_get_current_win()
  key = key or window_keys[win]
  local view = store(key)
  local state = view.attached_windows[win]
  if state == nil then
    for _, candidate in pairs(view.attached_windows) do
      candidate.follow_tail = enabled == true
    end
  else
    state.follow_tail = enabled == true
  end
  if enabled then
    scroll_to_tail(key)
  end
end

function M.is_following_tail(win, key)
  win = win or vim.api.nvim_get_current_win()
  key = key or window_keys[win]
  local view = store(key)
  local state = view.attached_windows[win]
  if state ~= nil then
    return state.follow_tail
  end
  for _, candidate in pairs(view.attached_windows) do
    return candidate.follow_tail
  end
  return false
end

-- First and last row of a node.
local function node_rows(view, node_id)
  local mark = view.marks[node_id]
  local position = mark ~= nil
    and vim.api.nvim_buf_get_extmark_by_id(M.ensure(view.key), namespace, mark, { details = true }) or {}
  if #position == 0 then
    return nil
  end
  return position[1], position[3] and position[3].end_row or position[1]
end

local function node_height(view, node_id)
  local first, last = node_rows(view, node_id)
  return first and last - first + 1 or 0
end

local function node_at(view, row)
  for node_id in pairs(view.marks) do
    local first, last = node_rows(view, node_id)
    if first ~= nil and row >= first and row <= last then
      return view.last_projection and view.last_projection.nodes[node_id] or nil, first, last
    end
  end
  return nil
end

local function node_under_cursor(view, win)
  if not valid_window(win, view.key) then
    return nil
  end
  return node_at(view, vim.api.nvim_win_get_cursor(win)[1] - 1)
end

-- The row of a tool call or of the work with agents that the cursor is on.
---@return phenix.Row?
local function row_under_cursor(view, win)
  local node, first = node_under_cursor(view, win)
  return opens(node) and view.rows[node.id][vim.api.nvim_win_get_cursor(win)[1] - first] or nil
end

-- Open or close what the cursor is on, and keep the cursor on its line.
---@param change fun(mode: phenix.ViewMode): phenix.ViewMode
local function change_mode(view, win, node, change)
  local id = (row_under_cursor(view, win) or {}).node or node.id
  view.tool_modes[id] = change(view.tool_modes[id] or "compact")
  M.render_node(node, view.key)
  for index, row in ipairs(view.rows[node.id]) do
    if id == node.id or row.node == id then
      vim.api.nvim_win_set_cursor(win, { node_rows(view, node.id) + index, 0 })
      break
    end
  end
end

function M.set_tool_mode(win, key, mode)
  win = win or vim.api.nvim_get_current_win()
  key = key or window_keys[win]
  if key == nil then
    return false
  end
  local view = store(key)
  local node = node_under_cursor(view, win)
  if node == nil then
    return false
  end
  if node.kind == "thinking" then
    disclosure.set(view.disclosure, node.id, mode ~= "compact")
    M.render_node(node, key)
  elseif opens(node) then
    if mode ~= "compact" and mode ~= "human" and mode ~= "protocol" then
      return false
    end
    change_mode(view, win, node, function() return mode end)
  else
    return false
  end
  return true
end

function M.toggle_tool(win, key)
  win = win or vim.api.nvim_get_current_win()
  key = key or window_keys[win]
  if key == nil then
    return false
  end
  local view = store(key)
  local node = node_under_cursor(view, win)
  if node == nil then
    return false
  end
  if node.kind == "thinking" then
    disclosure.toggle(view.disclosure, node.id)
    M.render_node(node, key)
  elseif opens(node) then
    change_mode(view, win, node, function(mode) return mode == "compact" and "human" or "compact" end)
  else
    return false
  end
  return true
end

---The agents that the session of this chat started, to count them.
---@param agents table<string, phenix.Agent> by session
function M.set_agents(key, agents)
  local view = store(key)
  if vim.deep_equal(view.agents, agents) then
    return
  end
  view.agents = vim.deepcopy(agents)
  for _, id in ipairs(view.last_projection and view.last_projection.order or {}) do
    if view.last_projection.nodes[id].kind == "agents" and view.marks[id] ~= nil then
      M.render_node(view.last_projection.nodes[id], key)
    end
  end
end

---The chat of the agent that the line under the cursor is about.
---@return string? session_id
function M.agent_under_cursor(win)
  local view = window_keys[win] ~= nil and store(window_keys[win]) or nil
  local row = view and row_under_cursor(view, win)
  if row == nil then
    return nil
  end
  local node = view.last_projection.nodes[row.node] or {}
  local name = row.agent or node.agent
  for id, agent in pairs(view.agents) do
    if name ~= nil and agent.name == name then
      return id
    end
  end
  return node.origin and node.origin.session_id
end

local function replace(view, start_row, finish_row, lines)
  local target = M.ensure(view.key)
  vim.bo[target].modifiable = true
  if finish_row > start_row then
    -- Do not include the next node's row-zero boundary in the replacement:
    -- set_lines would collapse its left-gravity start mark into this node.
    local last = vim.api.nvim_buf_get_lines(target, finish_row - 1, finish_row, false)[1]
    vim.api.nvim_buf_set_text(target, start_row, 0, finish_row - 1, #last, lines)
  else
    vim.api.nvim_buf_set_lines(target, start_row, finish_row, false, lines)
  end
  vim.bo[target].modifiable = false
end

local function picture_width(view)
  local width
  for win in pairs(view.attached_windows) do
    if vim.api.nvim_win_is_valid(win) then
      width = math.min(width or math.huge, vim.api.nvim_win_get_width(win))
    end
  end
  return width or 80
end

local function style_user_extras(view, node, start_row, lines)
  local target = M.ensure(view.key)
  local first = start_row + 2
  local markers = {}
  for index, entry in ipairs(definitions(node)) do
    local ok, bytes = pcall(vim.base64.decode, entry.picture ~= nil and entry.picture.data or nil)
    if ok then
      pictures.show(target, node.id .. "#" .. index, { row = first + index - 1, bytes = bytes,
        mime_type = entry.picture.mime_type, max_rows = PICTURE_ROWS, width = picture_width(view) })
    end
    vim.api.nvim_buf_set_extmark(target, style_namespace, first + index - 1, 0,
      { end_col = #entry.line, hl_group = "Comment", priority = 111 })
    if entry.target ~= nil then
      markers[#markers + 1] = entry.target
    end
  end
  local text_row = heading_lines(node)
  for _, wanted in ipairs(markers) do
    local marker = reference.marker(wanted)
    for index, line in ipairs(lines) do
      local first, last = line:find(marker, 1, true)
      while first ~= nil do
        vim.api.nvim_buf_set_extmark(target, style_namespace, start_row + index - 1, first - 1,
          { end_col = last, hl_group = "PhenixReferenceMark", priority = 112 })
        -- Markdown takes a marker for a link and hides its brackets.
        for _, column in ipairs({ first, last }) do
          vim.api.nvim_buf_set_extmark(target, style_namespace, start_row + index - 1, column - 1,
            { end_col = column, conceal = line:sub(column, column), hl_group = "PhenixReferenceMark", priority = 200 })
        end
        if index > text_row then
          vim.api.nvim_buf_set_extmark(target, style_namespace, start_row + index - 1, last,
            { virt_text = { { reference.hint(wanted), "Comment" } }, virt_text_pos = "inline" })
        end
        first, last = line:find(marker, last + 1, true)
      end
    end
  end
end

-- Where a quoted passage is in the transcript: the last message before
-- `before` that contains it.
local function find_quote(view, target, before)
  local projection = view.last_projection
  if projection == nil or target.text == nil or target.text == "" then
    return nil
  end
  local limit = #projection.order
  for index, node_id in ipairs(projection.order) do
    if node_id == before then
      limit = index - 1
    end
  end
  for index = limit, 1, -1 do
    local node = projection.nodes[projection.order[index]]
    local role = node.kind == "message" and node.role or "other"
    local first, last = node_rows(view, node.id)
    if role == target.role and first ~= nil then
      first = first + heading_lines(node)
      local lines = vim.api.nvim_buf_get_lines(M.ensure(view.key), first, last + 1, false)
      local text = table.concat(lines, "\n")
      local from, to = text:find(target.text, 1, true)
      if from ~= nil then
        local head, body = text:sub(1, from - 1), text:sub(1, to)
        local _, row = head:gsub("\n", "")
        local _, end_row = body:gsub("\n", "")
        return { row = first + row, col = #head:match("[^\n]*$"),
          end_row = first + end_row, end_col = #body:match("[^\n]*$") }
      end
    end
  end
  return nil
end

local function same_reference(left, right)
  return left ~= nil and right ~= nil and left.number == right.number and left.text == right.text
end

-- All references of the chat: sent ones with their message, then the draft's.
local function each_reference(view, visit)
  local projection = view.last_projection
  for _, node_id in ipairs(projection ~= nil and projection.order or {}) do
    local node = projection.nodes[node_id]
    if node.kind == "message" and node.role == "user" and node.text:find("References:", 1, true) then
      local _, references = reference.parse(node.text)
      for _, target in ipairs(references) do
        visit(target, node_id)
      end
    end
  end
  for _, target in ipairs(view.draft_references) do
    visit(target, nil)
  end
end

local function mark_references(view)
  local target = M.ensure(view.key)
  vim.api.nvim_buf_clear_namespace(target, reference_namespace, 0, -1)
  each_reference(view, function(wanted, node_id)
    local place = wanted.kind == "quote" and find_quote(view, wanted, node_id) or nil
    if place ~= nil then
      if same_reference(view.pointed, wanted) then
        vim.api.nvim_buf_set_extmark(target, reference_namespace, place.row, place.col, {
          end_row = place.end_row, end_col = place.end_col, hl_group = "PhenixReference", priority = 113,
        })
      end
      vim.api.nvim_buf_set_extmark(target, reference_namespace, place.end_row, place.end_col, {
        virt_text = { { string.format(" [%d]", wanted.number), "PhenixReferenceMark" } },
        virt_text_pos = "inline", right_gravity = false,
      })
    end
  end)
end

local function schedule_references(view)
  if view.references_scheduled then
    return
  end
  view.references_scheduled = true
  vim.schedule(function()
    view.references_scheduled = false
    if view.buffer ~= nil and vim.api.nvim_buf_is_valid(view.buffer) then
      mark_references(view)
    end
  end)
end

---@param references phenix.Reference[]
function M.set_draft_references(key, references)
  local view = store(key)
  if not vim.deep_equal(view.draft_references, references) then
    view.draft_references = references
    schedule_references(view)
  end
end

---Show the passage of this reference while the cursor is on its marker.
---@param target? phenix.Reference
function M.point_at(key, target)
  local view = store(key)
  if target ~= nil and target.kind ~= "quote" then
    target = nil
  end
  if target ~= view.pointed and not same_reference(target, view.pointed) then
    view.pointed = target
    mark_references(view)
  end
end

---The highest number that a reference of this chat has.
function M.last_reference(key)
  local last = 0
  each_reference(store(key), function(target)
    last = math.max(last, target.number)
  end)
  return last
end

---Prompts that wait for the running answer, shown below the transcript.
---@param texts string[]
function M.set_queued(key, texts)
  local view = store(key)
  if vim.deep_equal(view.queued, texts) then
    return
  end
  view.queued = vim.deepcopy(texts)
  M.draw_queued(view)
  scroll_to_tail(key)
end

function M.draw_queued(view)
  local target = M.ensure(view.key)
  vim.api.nvim_buf_clear_namespace(target, queue_namespace, 0, -1)
  local lines = {}
  for _, text in ipairs(view.queued) do
    local body = vim.trim((reference.parse(text)):gsub("%s+", " "))
    local room = math.max(10, picture_width(view) - 12)
    if vim.fn.strdisplaywidth(body) > room then
      body = vim.fn.strcharpart(body, 0, room) .. "…"
    end
    table.insert(lines, { { "Waiting: ", "DiagnosticWarn" }, { body, "Comment" } })
  end
  if #lines > 0 then
    vim.api.nvim_buf_set_extmark(target, queue_namespace, vim.api.nvim_buf_line_count(target) - 1, 0,
      { virt_lines = lines })
  end
end

local function body_range(view, node, first, last)
  first = first + heading_lines(node)
  local lines = vim.api.nvim_buf_get_lines(M.ensure(view.key), first, last + 1, false)
  while #lines > 0 and not lines[#lines]:match("%S") do
    table.remove(lines)
  end
  return first, lines
end

local function bullet(line)
  local indent = line:match("^(%s*)[-*+]%s") or line:match("^(%s*)%d+[.)]%s")
  return indent and #indent
end

-- The list item, code block or paragraph at a line of a message.
local function passage(lines, at)
  local fence
  for index, line in ipairs(lines) do
    if line:match("^%s*```") then
      if fence == nil then
        fence = index
      elseif at >= fence and at <= index then
        return fence, index
      else
        fence = nil
      end
    end
  end
  while at < #lines and not lines[at]:match("%S") do
    at = at + 1
  end
  local first, last = at, at
  while first > 1 and bullet(lines[first]) == nil and lines[first - 1]:match("%S") do
    first = first - 1
  end
  local indent = bullet(lines[first])
  while last < #lines and lines[last + 1]:match("%S")
    and not (indent ~= nil and (bullet(lines[last + 1]) or math.huge) <= indent)
    and not (indent == nil and bullet(lines[last + 1]) ~= nil) do
    last = last + 1
  end
  return first, last
end

---What to quote from the transcript: the selection, or the passage that the
---cursor is in.
---@param range? { [1]: integer, [2]: integer } 1-based lines
---@return table? item for the prompt
function M.quote(win, range)
  local key = window_keys[win]
  if key == nil then
    return nil
  end
  local view = store(key)
  local buffer = M.ensure(key)
  local mode = vim.fn.mode()
  local cursor = vim.api.nvim_win_get_cursor(win)
  local from, to = { cursor[1], 0 }, { cursor[1], 0 }
  local chars = range == nil and mode == "v"
  local lines_only = range ~= nil or mode == "V" or mode == "\22"
  if range ~= nil then
    from, to = { range[1], 0 }, { range[2], 0 }
  elseif chars or lines_only then
    local start = vim.fn.getpos("v")
    from = { start[2], start[3] - 1 }
    if from[1] > to[1] or (from[1] == to[1] and from[2] > cursor[2]) then
      from, to = { cursor[1], cursor[2] }, from
    else
      to = { cursor[1], cursor[2] }
    end
  end
  local node, node_first, node_last = node_at(view, from[1] - 1)
  if node == nil then
    return nil
  end
  local first, lines = body_range(view, node, node_first, node_last)
  if #lines == 0 then
    return nil
  end
  local text
  if chars or lines_only then
    -- One reference points into one message.
    local begin = math.max(from[1] - 1, first)
    local finish = math.min(to[1] - 1, first + #lines - 1)
    if finish < begin then
      return nil
    end
    local last_line = lines[finish - first + 1]
    local start_col = chars and begin == from[1] - 1 and math.min(from[2], #lines[begin - first + 1]) or 0
    local end_col = #last_line
    if chars and finish == to[1] - 1 and to[2] < #last_line then
      end_col = to[2] + 1 + vim.str_utf_end(last_line, to[2] + 1)
    end
    text = table.concat(vim.api.nvim_buf_get_text(buffer, begin, start_col, finish, end_col, {}), "\n")
  else
    local at = math.min(math.max(from[1] - first, 1), #lines)
    local begin, finish = passage(lines, at)
    text = table.concat(lines, "\n", begin, finish)
  end
  text = vim.trim(text)
  if text == "" then
    return nil
  end
  return { kind = "quote", role = node.kind == "message" and node.role or "other", text = text }
end

---What Enter on a line means: the reference or the session that is named there.
---@return phenix.Reference? target
---@return string? session_id
function M.link(win)
  local key = window_keys[win]
  local view = key ~= nil and store(key) or nil
  local node, first = nil, nil
  if view ~= nil then
    node, first = node_under_cursor(view, win)
  end
  if node ~= nil and node.kind == "agents" and (row_under_cursor(view, win) or {}).agent then
    return nil, M.agent_under_cursor(win)
  end
  if node == nil or node.kind ~= "message" or node.role ~= "user" then
    return nil
  end
  local cursor = vim.api.nvim_win_get_cursor(win)
  if node.origin ~= nil and cursor[1] - 1 == first then
    return nil, node.origin.session_id
  end
  local _, references = reference.parse(node.text)
  local line = vim.api.nvim_get_current_line()
  for _, target in ipairs(references) do
    local marker = reference.marker(target)
    local from, to = line:find(marker, 1, true)
    while from ~= nil do
      -- A line of the list above the text belongs to its reference entirely.
      if from == 1 and line == marker .. " " .. reference.label(target)
        or cursor[2] >= from - 1 and cursor[2] < to then
        return vim.tbl_extend("force", target, { message = node.id })
      end
      from, to = line:find(marker, to + 1, true)
    end
  end
  return nil
end

---Move a transcript window to the passage that a reference quotes.
---@return boolean
function M.reveal(win, target)
  local key = window_keys[win]
  local place
  if key ~= nil and target.kind == "image" then
    local view = store(key)
    local node = view.last_projection.nodes[target.message]
    for index, entry in ipairs(definitions(node)) do
      if entry.target ~= nil and entry.target.number == target.number then
        local row = node_rows(view, node.id) + 1 + index
        place = { row = row, col = 0, end_row = row, end_col = #entry.line }
      end
    end
  elseif key ~= nil then
    place = find_quote(store(key), target, target.message)
  end
  if place == nil then
    return false
  end
  M.set_follow_tail(false, win, key)
  vim.api.nvim_win_set_cursor(win, { place.row + 1, place.col })
  vim.hl.range(M.ensure(key), flash_namespace, "PhenixReference", { place.row, place.col },
    { place.end_row, place.end_col }, { timeout = 1000, priority = 113 })
  return true
end

local function style_node(view, node, start_row, lines)
  local target = M.ensure(view.key)
  vim.api.nvim_buf_clear_namespace(target, style_namespace, start_row, start_row + math.max(#lines, 1))
  -- The empty line at the end of a node separates it from the next one.
  local function fill(group_name)
    for index = 1, #lines - 1 do
      vim.api.nvim_buf_set_extmark(target, style_namespace, start_row + index - 1, 0,
        { line_hl_group = group_name, priority = 100 })
    end
  end
  local function title(group_name)
    vim.api.nvim_buf_set_extmark(target, style_namespace, start_row, 0,
      { end_col = #(lines[1] or ""), hl_group = group_name, priority = 111 })
  end
  if node.kind == "message" and node.role == "user" then
    style_user_extras(view, node, start_row, lines)
    fill(node.origin and "PhenixAgentsBody" or "PhenixUserMessage")
    title(node.origin and "PhenixAgentTitle" or "PhenixUserName")
  elseif opens(node) then
    rows.highlight(target, style_namespace, start_row, view.rows[node.id])
  elseif node.kind == "message" then
    if not node.continued then
      title("PhenixAssistantName")
    end
  elseif node.kind == "diagnostic" then
    local bad = node.severity == "error"
    fill(bad and "PhenixFailure" or "PhenixWarning")
    title(bad and "DiagnosticError" or "DiagnosticWarn")
  else
    title(node.kind == "review" and "DiagnosticInfo" or "Comment")
  end
end

-- Only what people and models wrote is Markdown, each message for itself. A
-- star in the output of a command is a star, and a code block that a message
-- does not close ends with it.
local function mark_markdown(view)
  local target = M.ensure(view.key)
  local projection = view.last_projection
  if projection == nil or vim.treesitter.highlighter.active[target] == nil then
    return
  end
  local regions = {}
  local function add(first, last)
    if last > first then
      regions[#regions + 1] = { { first, 0, last, 0 } }
    end
  end
  for _, id in ipairs(projection.order) do
    local node = projection.nodes[id]
    local first, last = node_rows(view, id)
    if first ~= nil and node.kind == "message" then
      add(first + heading_lines(node), last)
    elseif first ~= nil and view.rows[id] ~= nil then
      local from
      for index, row in ipairs(view.rows[id]) do
        if row.markdown then
          from = from or first + index - 1
        elseif from ~= nil then
          add(from, first + index - 1)
          from = nil
        end
      end
      if from ~= nil then
        add(from, first + #view.rows[id])
      end
    end
  end
  vim.treesitter.get_parser(target):set_included_regions(regions)
end

local function schedule_markdown(view)
  if view.markdown_scheduled then
    return
  end
  view.markdown_scheduled = true
  vim.schedule(function()
    view.markdown_scheduled = false
    if view.buffer ~= nil and vim.api.nvim_buf_is_valid(view.buffer) then
      mark_markdown(view)
    end
  end)
end

function M.render_node(node, key)
  local view = store(key)
  local target = M.ensure(key)
  local existing = view.marks[node.id]
  local previous = existing == nil and opens(node) and beside(view, node, -1)
  if previous and view.marks[previous.id] ~= nil and #view.rows[previous.id] < node_height(view, previous.id) then
    -- Take the empty line away that the call before ended with.
    M.render_node(previous, key)
  end
  local lines = lines_for(view, node)
  local start_row
  if existing ~= nil then
    local position = vim.api.nvim_buf_get_extmark_by_id(target, namespace, existing, { details = true })
    if #position == 0 then
      view.marks[node.id] = nil
      return M.render_node(node, key)
    end
    start_row = position[1]
    local finish_row = (position[3].end_row or position[1]) + 1
    replace(view, start_row, finish_row, lines)
  else
    start_row = vim.api.nvim_buf_line_count(target)
    if start_row == 1 and vim.api.nvim_buf_get_lines(target, 0, 1, false)[1] == "" then
      start_row = 0
      replace(view, 0, 1, lines)
    else
      replace(view, start_row, start_row, lines)
    end
  end
  local end_row = start_row + math.max(#lines - 1, 0)
  view.marks[node.id] = vim.api.nvim_buf_set_extmark(target, namespace, start_row, 0, {
    id = existing,
    end_row = end_row,
    end_col = #(lines[#lines] or ""),
    right_gravity = false,
  })
  style_node(view, node, start_row, lines)
  schedule_references(view)
  schedule_markdown(view)
  if #view.queued > 0 then
    M.draw_queued(view)
  end
  scroll_to_tail(key)
end

---Take out the messages that are part of another node now.
function M.remove_folded(projection, key)
  local view = store(key)
  local shown = {}
  for _, id in ipairs(projection.order) do
    shown[id] = true
  end
  for id, mark in pairs(view.marks) do
    if not shown[id] then
      local first, last = node_rows(view, id)
      local target = M.ensure(key)
      vim.bo[target].modifiable = true
      vim.api.nvim_buf_set_lines(target, first, last + 1, false, {})
      vim.bo[target].modifiable = false
      vim.api.nvim_buf_del_extmark(target, namespace, mark)
      view.marks[id] = nil
    end
  end
end

function M.remember_projection(projection, key)
  store(key).last_projection = vim.deepcopy(projection)
end

function M.render_projection(projection, key)
  local view = store(key)
  M.remember_projection(projection, key)
  local target = M.ensure(key)
  vim.bo[target].modifiable = true
  vim.api.nvim_buf_set_lines(target, 0, -1, false, {})
  vim.api.nvim_buf_clear_namespace(target, namespace, 0, -1)
  vim.api.nvim_buf_clear_namespace(target, style_namespace, 0, -1)
  pictures.clear(target)
  vim.bo[target].modifiable = false
  view.marks = {}
  view.rows = {}
  for _, id in ipairs(projection.order) do
    M.render_node(projection.nodes[id], key)
  end
  scroll_to_tail(key)
end

-- A picture that just got its rows moves the end of the transcript.
vim.api.nvim_create_autocmd("User", {
  group = group,
  pattern = "PhenixPicture",
  callback = function(args)
    for key, view in pairs(stores) do
      if view.buffer == args.data.buffer then
        scroll_to_tail(key)
      end
    end
  end,
})

vim.api.nvim_create_autocmd("WinScrolled", {
  group = group,
  callback = function(args)
    local win = tonumber(args.match)
    if win ~= nil and window_keys[win] ~= nil then
      update_follow_tail(win)
    end
  end,
})

vim.api.nvim_create_autocmd({ "CursorMoved", "CursorMovedI" }, {
  group = group,
  callback = function()
    local win = vim.api.nvim_get_current_win()
    if window_keys[win] ~= nil then
      update_follow_tail(win)
    end
  end,
})

vim.api.nvim_create_autocmd("WinClosed", {
  group = group,
  callback = function(args)
    local win = tonumber(args.match)
    if win ~= nil then
      M.detach_window(win)
    end
  end,
})

return M
