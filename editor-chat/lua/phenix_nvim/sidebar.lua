local config = require("phenix_nvim.config")
local auth_ui = require("phenix_nvim.ui.auth")
local state = require("phenix_nvim.state")
local runtime = require("phenix_nvim.runtime")
local session_title = require("phenix_nvim.session_title")
local attachments = require("phenix_nvim.compose.attachments")
local compose = require("phenix_nvim.compose.buffer")
local transcript = require("phenix_nvim.transcript.buffer")
local transcript_controller = require("phenix_nvim.transcript.controller")
local winbar = require("phenix_nvim.winbar")

local M = {}
local group = vim.api.nvim_create_augroup("phenix-sidebar", { clear = true })
local surfaces = {}
local hosts = {}
local children = {}
local next_surface_id = 0
local reconciling = false
local primary_decks = {}
local primary_compose_claimed = false
-- What the prompt leaves of the transcript in a low window.
local MIN_TRANSCRIPT = 3
-- The most that the text of a prompt takes of its window before it scrolls.
local MAX_TEXT = 1 / 3

local function valid_window(win)
  return win ~= nil and vim.api.nvim_win_is_valid(win)
end

local function valid_tab(tab)
  return tab ~= nil and vim.api.nvim_tabpage_is_valid(tab)
end

local function surface_buffer_name(surface)
  return "phenix://chat/" .. tostring(surface.id)
end

local function ensure_host_buffer(surface)
  if surface.host_buffer ~= nil and vim.api.nvim_buf_is_valid(surface.host_buffer) then
    return surface.host_buffer
  end
  local target = vim.api.nvim_create_buf(false, true)
  surface.host_buffer = target
  vim.bo[target].buftype = "nofile"
  vim.bo[target].bufhidden = "hide"
  vim.bo[target].swapfile = false
  vim.bo[target].modifiable = false
  vim.bo[target].filetype = "phenix-sidebar"
  vim.b[target].phenix_internal = true
  vim.b[target].phenix_role = "host"
  vim.b[target].phenix_surface_id = surface.id
  vim.api.nvim_buf_set_name(target, surface_buffer_name(surface))
  return target
end

local function window_matches(win, surface, target)
  return valid_window(win)
    and valid_tab(surface.tab)
    and vim.api.nvim_win_get_tabpage(win) == surface.tab
    and vim.api.nvim_win_get_buf(win) == target
end

local function host_matches(surface)
  return window_matches(surface.host_win, surface, ensure_host_buffer(surface))
end

local function repair_host(surface)
  if surface == nil
    or surface.closing
    or not valid_tab(surface.tab)
    or not valid_window(surface.host_win)
    or vim.api.nvim_win_get_tabpage(surface.host_win) ~= surface.tab
  then
    return false
  end
  local target = ensure_host_buffer(surface)
  if vim.api.nvim_win_get_buf(surface.host_win) ~= target then
    local ok = pcall(vim.api.nvim_win_set_buf, surface.host_win, target)
    if not ok then
      return false
    end
  end
  return host_matches(surface)
end

local function sidebar_width(value)
  if value <= 1 then
    return math.max(20, math.floor(vim.o.columns * value))
  end
  return math.max(1, math.floor(value))
end

local function apply_host_options(surface)
  local win = surface.host_win
  if not valid_window(win) then
    return
  end
  vim.wo[win].winfixwidth = false
  vim.wo[win].wrap = false
  vim.wo[win].number = false
  vim.wo[win].relativenumber = false
  vim.wo[win].signcolumn = "no"
  vim.wo[win].foldcolumn = "0"
  vim.wo[win].cursorline = false
  vim.wo[win].winbar = ""
  vim.wo[win].statusline = " "
  vim.w[win].phenix_sidebar_host = true
  vim.w[win].phenix_surface_id = surface.id
  vim.w[win].phenix_window_selectable = false
end

local function remember_cursor(surface)
  if surface ~= nil and valid_window(surface.compose_win) then
    surface.deck.current.compose_cursor = vim.api.nvim_win_get_cursor(surface.compose_win)
  end
end

-- What the rest of the client reads: the chat that this window shows now.
local function mirror(surface)
  local chat = surface.deck.current
  surface.session_id = chat.session_id
  surface.compose = chat.compose
  surface.transcript_key = chat.transcript_key
  surface.session_binding_generation = chat.binding_generation
end

local function untrack_child(win)
  if win ~= nil then
    children[win] = nil
  end
end

local function untrack_host(win)
  if win ~= nil then
    hosts[win] = nil
  end
end

local function detach_children(surface)
  if surface == nil then
    return
  end
  winbar.detach(surface.transcript_win, surface.compose_win)
  compose.detach_window(surface.compose_win)
  transcript.detach_window(surface.transcript_win)
  untrack_child(surface.transcript_win)
  untrack_child(surface.compose_win)
end

local function close_window(win)
  if valid_window(win) then
    pcall(vim.api.nvim_win_close, win, true)
  end
end

local function unregister(surface)
  surfaces[surface.id] = nil
  untrack_host(surface.host_win)
  untrack_child(surface.transcript_win)
  untrack_child(surface.compose_win)
end

local host_option_names = {
  "winfixwidth",
  "wrap",
  "number",
  "relativenumber",
  "signcolumn",
  "foldcolumn",
  "cursorline",
  "winbar",
  "statusline",
}

local function snapshot_host(win)
  if not valid_window(win) then
    return nil
  end
  local options = {}
  for _, name in ipairs(host_option_names) do
    options[name] = vim.wo[win][name]
  end
  return {
    buffer = vim.api.nvim_win_get_buf(win),
    cursor = vim.api.nvim_win_get_cursor(win),
    options = options,
  }
end

local function restore_host(surface)
  local snapshot = surface.restore_host
  local win = surface.host_win
  if snapshot == nil or not valid_window(win) then
    return false
  end
  if vim.api.nvim_buf_is_valid(snapshot.buffer) then
    pcall(vim.api.nvim_win_set_buf, win, snapshot.buffer)
  end
  for name, value in pairs(snapshot.options or {}) do
    pcall(function()
      vim.wo[win][name] = value
    end)
  end
  vim.w[win].phenix_sidebar_host = nil
  vim.w[win].phenix_surface_id = nil
  vim.w[win].phenix_window_selectable = nil
  pcall(vim.api.nvim_win_set_cursor, win, snapshot.cursor or { 1, 0 })
  return true
end

local function close_attachments(surface)
  local win = surface.attachments_win
  surface.attachments_win = nil
  untrack_child(win)
  if valid_window(win) then
    if vim.api.nvim_get_current_win() == win and valid_window(surface.compose_win) then
      vim.api.nvim_set_current_win(surface.compose_win)
    end
    vim.api.nvim_win_call(win, function() vim.cmd("noautocmd close!") end)
  end
end

local function release_surface(surface)
  if surface == nil or surface.closing then
    return
  end
  surface.closing = true
  remember_cursor(surface)
  detach_children(surface)
  close_attachments(surface)
  close_window(surface.compose_win)
  close_window(surface.transcript_win)
  unregister(surface)
end

local function close_surface(surface, close_host)
  if surface == nil or surface.closing then
    return
  end
  local restore = close_host and surface.restore_host ~= nil and valid_window(surface.host_win)
  release_surface(surface)
  if restore then
    restore_host(surface)
  elseif close_host then
    close_window(surface.host_win)
  end
end

local function geometry(surface)
  local width = math.max(1, vim.api.nvim_win_get_width(surface.host_win))
  local height = math.max(2, vim.api.nvim_win_get_height(surface.host_win))
  local requested_compose = math.max(1, math.floor(config.get().compose_height))
  local win = surface.compose_win
  if valid_window(win) then
    -- The prompt grows with its text. Its bar has up to two rows.
    local text = vim.api.nvim_win_text_height(win, {}).all
    local most = math.min(math.floor(height * MAX_TEXT), height - MIN_TRANSCRIPT - 2)
    requested_compose = math.max(requested_compose, math.min(text, most) + 2)
  end
  local compose_height = math.min(requested_compose, height - 1)
  local transcript_height = math.max(1, height - compose_height)
  return {
    width = width,
    transcript_height = transcript_height,
    compose_height = compose_height,
  }
end

-- Rows for what is attached to the prompt, with their bar. The transcript gives
-- them up, so that there is as much room to write as before.
---@return integer rows
---@return boolean previews
local function attachment_rows(surface, size)
  local rows, previews = attachments.rows(surface.compose, size.transcript_height - MIN_TRANSCRIPT - 1)
  return rows > 0 and rows + 1 or 0, previews
end

-- From top to bottom: the transcript, what is attached to the prompt if there is
-- anything, and the prompt.
local function float_config(surface, role)
  local size = geometry(surface)
  local attached = attachment_rows(surface, size)
  -- The prompt's bar has two rows if there is enough to say. Neovim gives a
  -- window bar one, so the first is the title of a border without sides.
  local title, edge
  if role == "compose" and size.compose_height > 3 then
    title, edge = winbar.prompt_title(surface, size.width)
  end
  local row, height = 0, size.transcript_height - attached
  if role == "attachments" then
    row, height = height, attached
  elseif role == "compose" then
    row, height = size.transcript_height, size.compose_height - (title and 1 or 0)
  end
  return {
    relative = "win",
    win = surface.host_win,
    anchor = "NW",
    row = row,
    col = 0,
    width = size.width,
    height = height,
    style = "minimal",
    border = title and { "", edge, "", "", "", "", "", "" } or "none",
    title = title,
    focusable = true,
    zindex = role == "transcript" and 60 or 61,
  }
end

local function ensure_float(surface, role, target)
  local field = role .. "_win"
  local win = surface[field]
  if window_matches(win, surface, target) then
    pcall(vim.api.nvim_win_set_config, win, float_config(surface, role))
    vim.w[win].phenix_sidebar_role = role
    vim.w[win].phenix_surface_id = surface.id
    vim.w[win].phenix_window_selectable = true
    children[win] = surface
    return win
  end

  untrack_child(win)
  close_window(win)
  win = vim.api.nvim_open_win(target, false, float_config(surface, role))
  surface[field] = win
  if role == "compose" then
    pcall(vim.api.nvim_win_set_cursor, win, surface.deck.current.compose_cursor)
  end
  children[win] = surface
  vim.w[win].phenix_sidebar_role = role
  vim.w[win].phenix_surface_id = surface.id
  vim.w[win].phenix_window_selectable = true
  return win
end

-- Open, move or close the window with the attachments of the prompt.
local function place_attachments(surface)
  local size = geometry(surface)
  local rows, previews = attachment_rows(surface, size)
  if rows == 0 then
    close_attachments(surface)
    attachments.clear(surface.compose)
    return
  end
  local win = ensure_float(surface, "attachments", compose.attachments(surface.compose))
  attachments.render(surface.compose, size.width, previews)
  vim.wo[win].wrap = false
  vim.wo[win].winbar = winbar.attachments(attachments.count(surface.compose), size.width)
end

-- After a change of the text, the attachments or the bar's height.
local function place_prompt(surface)
  local transcript_win, compose_win = surface.transcript_win, surface.compose_win
  if surface.closing or not valid_window(transcript_win) or not valid_window(compose_win) then
    return
  end
  local follow = transcript.is_following_tail(transcript_win, surface.transcript_key)
  place_attachments(surface)
  vim.api.nvim_win_set_config(compose_win, float_config(surface, "compose"))
  if vim.api.nvim_win_text_height(compose_win, {}).all <= vim.api.nvim_win_get_height(compose_win) then
    -- It scrolled for the new line before it grew.
    vim.api.nvim_win_call(compose_win, function() vim.fn.winrestview({ topline = 1, skipcol = 0 }) end)
  end
  local options = float_config(surface, "transcript")
  if options.height ~= vim.api.nvim_win_get_height(transcript_win) then
    vim.api.nvim_win_set_config(transcript_win, options)
    if follow then
      transcript.set_follow_tail(true, transcript_win, surface.transcript_key)
    end
  end
end

local function focus_child(surface, role)
  if surface == nil or not valid_tab(surface.tab) or vim.api.nvim_get_current_tabpage() ~= surface.tab then
    return
  end
  if role == "attachments" and not valid_window(surface.attachments_win) then
    role = "compose"
  end
  local win = surface[role .. "_win"]
  if valid_window(win) then
    surface.selected_role = role
    runtime.activate_session(surface.session_id)
    vim.api.nvim_set_current_win(win)
  end
end

local function sync_surface(surface)
  if surface == nil or surface.closing or not repair_host(surface) then
    return false
  end
  apply_host_options(surface)
  transcript_controller.bind(surface.transcript_key, surface.session_id)
  local transcript_win = ensure_float(surface, "transcript", transcript.ensure(surface.transcript_key))
  local compose_win = ensure_float(surface, "compose", compose.ensure(surface.compose))
  transcript.attach_window(surface.transcript_key, transcript_win)
  compose.attach_window(surface.compose, compose_win)
  local transcript_key, document = surface.transcript_key, surface.compose
  -- The windows may have moved with their host.
  surface.layout = nil
  compose.on_references(document, function(references)
    transcript.set_draft_references(transcript_key, references)
    if surface.compose ~= document or surface.closing then return end
    -- This comes with every typed character.
    local numbers = vim.tbl_map(function(item) return item.number or 0 end, document.items)
    local layout = { compose_win, geometry(surface), numbers }
    if not vim.deep_equal(layout, surface.layout) then
      surface.layout = layout
      place_prompt(surface)
    end
  end)
  winbar.attach(transcript_win, compose_win, surface, function() place_prompt(surface) end)
  compose.on_point(document, function(target)
    transcript.point_at(transcript_key, target)
  end)
  local transcript_buffer = vim.api.nvim_win_get_buf(transcript_win)
  local attachments_buffer = compose.attachments(document)
  local function prompt_insert()
    if M.focus_compose(M.current_surface() or surface) ~= nil then
      vim.cmd.startinsert()
    end
  end
  for _, key in ipairs({
    "i",
    "I",
    "a",
    "A",
    "o",
    "O",
    "s",
    "S",
    "C",
    "R",
    "c",
    "cc",
    "gI",
    "gi",
    "gR",
    "<Insert>",
  }) do
    for _, buffer in ipairs({ transcript_buffer, attachments_buffer }) do
      vim.keymap.set("n", key, prompt_insert, {
        buf = buffer,
        silent = true,
        desc = "Type in the Phenix prompt",
      })
    end
  end
  local function map_children(key, callback, description)
    for _, buffer in ipairs({ transcript_buffer, attachments_buffer, compose.ensure(document) }) do
      vim.keymap.set("n", key, callback, {
        buf = buffer,
        silent = true,
        desc = description,
      })
    end
  end

  -- The keys that Neovim and this distribution use for the next and previous
  -- buffer swap the chats of this window.
  for key, offset in pairs({ ["]b"] = 1, ["[b"] = -1, L = 1, H = -1 }) do
    map_children(key, function()
      M.cycle_chat(offset * vim.v.count1, surface)
    end, offset > 0 and "Next chat in this window" or "Previous chat in this window")
  end
  -- Neovim looks for a neighbour among the windows below the floats, so the
  -- parts of one chat would not find each other.
  for key, down in pairs({ k = false, j = true }) do
    for _, lhs in ipairs({ "<C-w>" .. key, "<C-w><C-" .. key .. ">" }) do
      map_children(lhs, function()
        local roles = { "transcript", "compose" }
        if valid_window(surface.attachments_win) then table.insert(roles, 2, "attachments") end
        local index = vim.fn.index(roles, vim.w.phenix_sidebar_role) + 1
        local role = roles[index + (down and 1 or -1)]
        if role == nil then
          vim.api.nvim_set_current_win(surface.host_win)
          vim.cmd.wincmd(key)
        else
          focus_child(surface, role)
        end
      end, "Go to the part of the Phenix chat " .. (down and "below" or "above"))
    end
  end
  map_children("<C-w>n", function()
    M.new("sidebar", surface, { command = "aboveleft new" })
  end, "Open a new Phenix chat in a new split")
  map_children("<C-w>v", function()
    M.new("sidebar", surface, { command = "rightbelow vsplit" })
  end, "Open a new Phenix chat beside this one")
  map_children("<C-w>s", function()
    M.new("sidebar", surface, { command = "rightbelow split" })
  end, "Open a new Phenix chat below this one")

  for key, direction in pairs({
    ["<C-w>H"] = "left",
    ["<C-w>L"] = "right",
    ["<C-w>K"] = "up",
    ["<C-w>J"] = "down",
    ["<C-w>T"] = "tab",
  }) do
    local target_direction = direction
    map_children(key, function()
      M.move_window(target_direction, surface)
    end, "Move Phenix chat " .. target_direction)
  end

  for key, command in pairs({
    ["<C-w>r"] = "wincmd r",
    ["<C-w>R"] = "wincmd R",
    ["<C-w>x"] = "wincmd x",
    ["<C-w>="] = "wincmd =",
    ["<C-w>+"] = "wincmd +",
    ["<C-w>-"] = "wincmd -",
    ["<C-w><"] = "wincmd <",
    ["<C-w>>"] = "wincmd >",
  }) do
    local host_command = command
    map_children(key, function()
      M.host_command(host_command, surface)
    end, "Apply window operation to Phenix chat host")
  end
  return true
end

local function reconcile_surface(surface)
  if surface == nil or surface.closing then
    return nil
  end
  if not repair_host(surface) or not sync_surface(surface) then
    close_surface(surface, false)
    return nil
  end
  return surface
end

local function surface_for_window(win)
  return hosts[win] or children[win]
end

local function current_surface()
  local win = vim.api.nvim_get_current_win()
  local direct = surface_for_window(win)
  if direct ~= nil and not direct.closing then
    return direct
  end
  local tab = vim.api.nvim_get_current_tabpage()
  local found
  for _, surface in pairs(surfaces) do
    if not surface.closing and surface.tab == tab then
      if found ~= nil then
        return nil
      end
      found = surface
    end
  end
  return found
end

local function redirect_host_focus(surface)
  if surface == nil or surface.closing or surface.redirecting_host_focus then
    return
  end
  surface.redirecting_host_focus = true
  vim.schedule(function()
    surface.redirecting_host_focus = false
    if surfaces[surface.id] ~= surface or not repair_host(surface) then
      return
    end
    if vim.api.nvim_get_current_win() ~= surface.host_win then
      return
    end
    if not sync_surface(surface) then
      close_surface(surface, false)
      return
    end
    focus_child(surface, surface.selected_role or "compose")
  end)
end

local function primary_deck(tab)
  local value = primary_decks[tab]
  if value == nil then
    if not primary_compose_claimed then
      primary_compose_claimed = true
      value = state.new_deck(state.new_chat({
        compose = state.compose,
        compose_cursor = vim.deepcopy(state.remembered_compose_cursor),
        transcript_key = transcript.default_key(),
      }))
    else
      value = state.new_deck()
    end
    primary_decks[tab] = value
  end
  return value
end

local function create_surface(host_win, deck, metadata)
  -- :Phenix can open the first chat before the user calls setup().
  transcript_controller.start()
  next_surface_id = next_surface_id + 1
  metadata = metadata or {}
  local surface = {
    id = next_surface_id,
    tab = vim.api.nvim_win_get_tabpage(host_win),
    host_win = host_win,
    host_buffer = nil,
    transcript_win = nil,
    compose_win = nil,
    deck = deck or state.new_deck(),
    selected_role = "compose",
    redirecting_host_focus = false,
    closing = false,
    presentation = metadata.presentation or "sidebar",
    restore_host = metadata.restore_host,
  }
  mirror(surface)
  vim.api.nvim_win_set_buf(host_win, ensure_host_buffer(surface))
  surfaces[surface.id] = surface
  hosts[host_win] = surface
  apply_host_options(surface)
  sync_surface(surface)
  return surface
end

local function create_sidebar_host(origin, command)
  local options = config.get()
  local host
  local split_command = command or (options.side == "left" and "topleft vsplit" or "botright vsplit")
  origin = origin or vim.api.nvim_get_current_win()
  vim.api.nvim_win_call(origin, function()
    vim.cmd(split_command)
    host = vim.api.nvim_get_current_win()
  end)
  if command == nil or command:find("vsplit", 1, true) ~= nil then
    pcall(vim.api.nvim_win_set_width, host, sidebar_width(options.width))
  end
  return host
end

local function source_window(origin)
  if origin ~= nil and valid_window(origin.host_win) then
    return origin.host_win
  end
  local win = vim.api.nvim_get_current_win()
  local surface = surface_for_window(win)
  if surface ~= nil then
    return surface.host_win
  end
  local config = vim.api.nvim_win_get_config(win)
  if config.relative ~= "" then
    return nil
  end
  return win
end

function M.is_open()
  return current_surface() ~= nil
end

function M.current()
  return current_surface()
end

function M.current_surface()
  return current_surface()
end

function M.surface_by_id(id)
  local surface = surfaces[id]
  return surface ~= nil and not surface.closing and surface or nil
end

function M.surface_for_document(document)
  for _, surface in pairs(surfaces) do
    if not surface.closing and surface.compose == document then
      return surface
    end
  end
  return nil
end

---@return phenix.Chat?
function M.chat_for_document(document)
  for _, surface in pairs(surfaces) do
    for _, chat in ipairs(surface.closing and {} or surface.deck.chats) do
      if chat.compose == document then
        return chat
      end
    end
  end
  return nil
end

function M.surface_for_window(win)
  return surface_for_window(win or vim.api.nvim_get_current_win())
end

function M.remember_cursor()
  remember_cursor(current_surface())
end

function M.open()
  local surface = current_surface()
  if surface ~= nil and reconcile_surface(surface) ~= nil then
    winbar.refresh()
    focus_child(surface, "compose")
    return surface
  end

  local tab = vim.api.nvim_get_current_tabpage()
  local deck = primary_deck(tab)
  if #deck.chats == 1 and deck.current.session_id == nil then
    deck.current.session_id = runtime.active_session()
  end
  surface = create_surface(create_sidebar_host(), deck, { presentation = "sidebar" })
  focus_child(surface, "compose")
  return surface
end

function M.new(mode, origin, options)
  mode = mode or "sidebar"
  options = options or {}
  local origin_win = source_window(origin)
  local host
  local metadata = { presentation = mode }

  if mode == "sidebar" then
    if origin_win == nil then
      return nil, "sidebar presentation requires a normal source window"
    end
    host = create_sidebar_host(origin_win, options.command)
  elseif mode == "tab" then
    vim.cmd("tabnew")
    local editor = vim.api.nvim_get_current_win()
    host = create_sidebar_host(editor)
  elseif mode == "curr_window" then
    if origin_win == nil then
      return nil, "current window is not a normal window"
    end
    local existing = surface_for_window(origin_win)
    if existing ~= nil then
      metadata.restore_host = existing.restore_host
      release_surface(existing)
    else
      metadata.restore_host = snapshot_host(origin_win)
    end
    host = origin_win
  elseif mode == "fullscreen" then
    vim.cmd("tabnew")
    host = vim.api.nvim_get_current_win()
  else
    return nil, "unknown Phenix presentation mode: " .. tostring(mode)
  end

  local surface = create_surface(host, nil, metadata)
  if options.session_id ~= nil then
    surface.deck.current.session_id = options.session_id
    mirror(surface)
    sync_surface(surface)
  end
  focus_child(surface, "compose")
  return surface
end

function M.close()
  close_surface(current_surface(), true)
end


function M.host_command(command, surface)
  surface = surface or current_surface()
  if surface == nil or type(command) ~= "string" or command == "" then
    return nil
  end
  local moved = surface.host_win
  surface.moving = true
  vim.api.nvim_win_call(moved, function()
    vim.cmd(command)
  end)
  surface.moving = nil
  if not valid_window(moved) then
    -- A window that goes to another tab page becomes a new one.
    surface.host_win = vim.fn.win_findbuf(surface.host_buffer)[1]
    untrack_host(moved)
    if surface.host_win ~= nil then hosts[surface.host_win] = surface end
  end
  if valid_window(surface.host_win) then
    surface.tab = vim.api.nvim_win_get_tabpage(surface.host_win)
  end
  sync_surface(surface)
  if surface.host_win ~= moved and valid_tab(surface.tab) then
    vim.api.nvim_set_current_tabpage(surface.tab)
    focus_child(surface, surface.selected_role or "compose")
  end
  M.reconcile()
  return true
end

function M.move_window(direction, surface)
  surface = surface or current_surface()
  if surface == nil then
    return nil
  end
  local commands = {
    left = "wincmd H",
    right = "wincmd L",
    up = "wincmd K",
    down = "wincmd J",
    top = "wincmd K",
    bottom = "wincmd J",
    tab = "wincmd T",
  }
  local command = commands[direction]
  if command == nil then
    return nil
  end
  return M.host_command(command, surface)
end

function M.toggle()
  local surface = current_surface()
  if surface ~= nil then
    close_surface(surface, true)
  else
    M.open()
  end
end

function M.focus_compose(target)
  local surface = type(target) == "table" and target.id ~= nil and target or current_surface()
  local document = type(target) == "table" and target.id == nil and target or nil
  if document ~= nil and (surface == nil or surface.compose ~= document) then
    for _, candidate in pairs(surfaces) do
      if candidate.compose == document then
        surface = candidate
        break
      end
    end
  end
  if surface == nil then
    M.open()
    surface = current_surface()
  end
  reconcile_surface(surface)
  focus_child(surface, "compose")
  return surface and surface.compose_win or nil
end

---The window that has this chat open, shown or not.
---@param chat phenix.Chat
function M.surface_for_chat(chat)
  for _, surface in pairs(surfaces) do
    if not surface.closing and vim.tbl_contains(surface.deck.chats, chat) then
      return surface
    end
  end
  return nil
end

---Give a chat its session. The chat may be hidden behind another one.
---@param chat phenix.Chat
---@param session_id? string
function M.bind_chat(chat, session_id)
  local surface = M.surface_for_chat(chat)
  if surface == nil then
    return nil
  end
  if chat.session_id ~= session_id then
    -- Distinguish A -> B -> A from a session that never switched. An old
    -- editor callback may not become current again by matching an ID.
    chat.binding_generation = chat.binding_generation + 1
  end
  if chat.session_id ~= nil and chat.session_id ~= session_id then
    chat.compose.last_reference = nil
  end
  chat.session_id = session_id
  if session_id ~= nil then
    session_title.title(session_id)
  end
  transcript_controller.bind(chat.transcript_key, session_id)
  if surface.deck.current == chat then
    mirror(surface)
    sync_surface(surface)
  else
    winbar.refresh()
  end
  return surface
end

function M.bind_session(session_id, surface)
  surface = surface or current_surface()
  if surface == nil or surface.closing then
    return nil
  end
  return M.bind_chat(surface.deck.current, session_id)
end

---Show another chat in the same window and keep the cursor's role.
---@param chat phenix.Chat
function M.show_chat(chat, surface)
  surface = surface or current_surface()
  if surface == nil or surface.closing then
    return nil
  end
  local deck = surface.deck
  if not vim.tbl_contains(deck.chats, chat) then
    table.insert(deck.chats, chat)
  end
  if deck.current == chat then
    chat.unread = nil
    winbar.refresh()
    return surface
  end
  local focused = children[vim.api.nvim_get_current_win()] == surface
  local transcript_win, compose_win = surface.transcript_win, surface.compose_win
  if valid_window(transcript_win) and valid_window(compose_win) then
    remember_cursor(surface)
    deck.current.transcript_view = {
      follow = transcript.is_following_tail(transcript_win, surface.transcript_key),
      view = vim.api.nvim_win_call(transcript_win, vim.fn.winsaveview),
    }
    transcript.detach_window(transcript_win)
    compose.detach_window(compose_win)
    -- Reuse the windows, so that a swap neither flickers nor moves the focus.
    vim.api.nvim_win_set_buf(transcript_win, transcript.ensure(chat.transcript_key))
    vim.api.nvim_win_set_buf(compose_win, compose.ensure(chat.compose))
  end
  deck.current = chat
  chat.unread = nil
  mirror(surface)
  if not sync_surface(surface) then
    return nil
  end
  pcall(vim.api.nvim_win_set_cursor, surface.compose_win, chat.compose_cursor)
  local saved = chat.transcript_view
  if saved == nil or saved.follow then
    transcript.set_follow_tail(true, surface.transcript_win, chat.transcript_key)
  else
    vim.api.nvim_win_call(surface.transcript_win, function()
      vim.fn.winrestview(saved.view)
    end)
    transcript.set_follow_tail(false, surface.transcript_win, chat.transcript_key)
  end
  if focused then
    focus_child(surface, surface.selected_role)
  end
  winbar.refresh()
  return surface
end

---@param session_id? string
---@return phenix.Chat
function M.add_chat(surface, session_id)
  local chat = state.new_chat()
  chat.session_id = session_id
  M.show_chat(chat, surface)
  return chat
end

---Show the chat `offset` places further, or the one at `index`.
function M.cycle_chat(offset, surface, index)
  surface = surface or current_surface()
  if surface == nil then
    return nil
  end
  local chats = surface.deck.chats
  if index == nil then
    for position, chat in ipairs(chats) do
      if chat == surface.deck.current then
        index = (position - 1 + offset) % #chats + 1
      end
    end
  end
  local chat = chats[index]
  return chat and M.show_chat(chat, surface)
end

---Take a chat out of its window. Its session stays saved and keeps running.
---Whether a chat in any window shows this session.
function M.has_chat(session_id)
  for _, surface in pairs(surfaces) do
    for _, chat in ipairs(surface.closing and {} or surface.deck.chats) do
      if chat.session_id == session_id then return true end
    end
  end
  return false
end

function M.remove_chat(chat, surface)
  surface = surface or M.surface_for_chat(chat)
  if surface == nil then
    return
  end
  local chats = surface.deck.chats
  for position, candidate in ipairs(chats) do
    if candidate == chat then
      if #chats == 1 then
        M.add_chat(surface)
      elseif surface.deck.current == chat then
        M.show_chat(chats[position + 1] or chats[position - 1], surface)
      end
      table.remove(chats, position)
      break
    end
  end
  winbar.refresh()
end

function M.current_compose()
  local surface = current_surface()
  return surface and surface.compose or state.compose
end

function M.buffers(surface)
  surface = surface or current_surface()
  if surface == nil then
    return transcript.ensure(), compose.ensure(state.compose)
  end
  return transcript.ensure(surface.transcript_key), compose.ensure(surface.compose)
end

function M.windows(surface)
  surface = surface or current_surface()
  if surface == nil or reconcile_surface(surface) == nil then
    return nil, nil, nil
  end
  return surface.transcript_win, surface.compose_win, surface.host_win
end

function M.is_host(win)
  return hosts[win or vim.api.nvim_get_current_win()] ~= nil
end

function M.is_selectable(win)
  return valid_window(win) and not M.is_host(win)
end

function M.reconcile()
  if reconciling then
    return
  end
  reconciling = true
  vim.schedule(function()
    reconciling = false
    local ids = {}
    for id in pairs(surfaces) do
      table.insert(ids, id)
    end
    for _, id in ipairs(ids) do
      local live = surfaces[id]
      if live ~= nil and not live.closing then
        if not valid_tab(live.tab) or not repair_host(live) then
          close_surface(live, false)
        else
          sync_surface(live)
        end
      end
    end
  end)
end

-- Mark a hidden chat whose session just finished something to read.
runtime.on_event(function(kind)
  if kind ~= "status" then
    return
  end
  for _, surface in pairs(surfaces) do
    for _, chat in ipairs(surface.deck.chats) do
      local running = chat.session_id ~= nil
        and runtime.status(chat.session_id).execution_state == "running"
      if chat.was_running and not running and chat ~= surface.deck.current then
        chat.unread = true
      end
      chat.was_running = running
    end
  end
end)

vim.api.nvim_create_autocmd("WinClosed", {
  group = group,
  callback = function(args)
    local closed = tonumber(args.match)
    if closed == nil then
      return
    end
    local surface = surface_for_window(closed)
    if surface == nil or surface.closing or surface.moving then
      return
    end
    if closed == surface.attachments_win then
      -- It stays while something is attached. Closing it only leaves it.
      vim.schedule(function()
        if surfaces[surface.id] == surface then M.focus_compose(surface) end
      end)
      return
    end
    vim.schedule(function()
      if surfaces[surface.id] == surface then
        -- A Phenix chat is an atomic surface. Closing either child is semantically
        -- the same action as closing its reservation host.
        close_surface(surface, closed ~= surface.host_win)
      end
    end)
  end,
})

vim.api.nvim_create_autocmd({ "BufWinLeave", "WinNew", "WinResized", "VimResized" }, {
  group = group,
  callback = M.reconcile,
})

vim.api.nvim_create_autocmd("TabLeave", {
  group = group,
  callback = function()
    local tab = vim.api.nvim_get_current_tabpage()
    for _, surface in pairs(surfaces) do
      if surface.tab == tab and not surface.closing then
        remember_cursor(surface)
        compose.detach_window(surface.compose_win)
      end
    end
  end,
})

vim.api.nvim_create_autocmd("TabEnter", {
  group = group,
  callback = M.reconcile,
})

vim.api.nvim_create_autocmd("WinEnter", {
  group = group,
  callback = function()
    local win = vim.api.nvim_get_current_win()
    if auth_ui.restoring_focus(win) then return end
    local surface = surface_for_window(win)
    if surface == nil or surface.closing then
      M.reconcile()
      return
    end
    if win == surface.host_win then
      redirect_host_focus(surface)
      return
    end
    if win == surface.transcript_win then
      surface.selected_role = "transcript"
      runtime.activate_session(surface.session_id)
    elseif win == surface.attachments_win then
      surface.selected_role = "attachments"
    elseif win == surface.compose_win then
      surface.selected_role = "compose"
      runtime.activate_session(surface.session_id)
    end
  end,
})

return M
