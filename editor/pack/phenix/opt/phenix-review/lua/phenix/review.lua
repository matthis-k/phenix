-- A change in a tab of its own: the explained panel and both sides of the code.
-- Both sides come from Git, at the commit that `A` merges.
local changes = require("phenix.review.changes")
local git = require("phenix.review.git")
local guide = require("phenix.review.guide")
local panel = require("phenix.review.panel")
local record = require("phenix.review.record")

local M = {}

---@class phenix.review.Review
---@field change phenix.review.Change
---@field hunks phenix.review.Hunk[]
---@field keys string[] what the user has seen is kept by these
---@field guide? table
---@field segments phenix.review.Segment[]
---@field rest integer[]
---@field order integer[] hunks as the panel lists them
---@field record phenix.review.Record
---@field newer? phenix.review.Change what the agent did since
---@field asked? boolean
---@field wrap boolean of the code
---@field tab integer
---@field windows { panel: integer, old: integer, new: integer }
---@field buffer integer of the panel
---@field files table<string, { old: integer, new: integer }>
---@field path? string the file on the screen
---@field current? integer the hunk where the user is
---@field targets table<integer, phenix.review.Target>
---@field diffopt string the user's

local WIDTH = 46
-- Without the user's options that hide changes, such as `iwhite`.
local DIFFOPT = "internal,filler,closeoff,indent-heuristic,inline:word,algorithm:histogram,linematch:60,context:6"
local EXPLAIN = "Explain your change for my review with the change-explain tool."
local HELP = {
  "<CR>     go to the hunk, finding or note",
  "<Tab>    mark the hunk as seen, go to the next one",
  "<S-Tab>  go to the previous hunk",
  "x        mark the hunk as seen or not seen",
  "c        write a note, on selected lines too; an empty one is removed",
  "S        send the notes to the agent",
  "A        approve: merge this commit into your checkout",
  "X        discard: delete the branch",
  "E        ask the agent to explain the change",
  "gw       wrap long lines, or keep both sides level",
  "gl       open the agent's file with language servers",
  "R        load what the agent did since",
  "q        close; notes stay",
}

local namespace = vim.api.nvim_create_namespace("phenix-review")
local cut_namespace = vim.api.nvim_create_namespace("phenix-review-cut")
local group = vim.api.nvim_create_augroup("phenix-review-view", { clear = true })
---@type table<integer, phenix.review.Review> by tab
local reviews = {}

local function say(text, level)
  vim.notify(text, level or vim.log.levels.INFO, { title = "Review" })
end

local function warn(text) say(text, vim.log.levels.WARN) end

local function save(review) record.write(review.change, review.record) end

local function decided()
  vim.api.nvim_exec_autocmds("User", { pattern = "PhenixReviewDecided", modeline = false })
end

local show, close

-- Panel ---------------------------------------------------------------------

local function render(review)
  local lines, marks, targets = panel.compose(review, vim.api.nvim_win_get_width(review.windows.panel))
  review.targets = targets
  vim.bo[review.buffer].modifiable = true
  vim.api.nvim_buf_set_lines(review.buffer, 0, -1, false, lines)
  vim.bo[review.buffer].modifiable = false
  vim.api.nvim_buf_clear_namespace(review.buffer, namespace, 0, -1)
  for _, mark in ipairs(marks) do
    vim.api.nvim_buf_set_extmark(review.buffer, namespace, mark[1], mark[2], { end_col = mark[3], hl_group = mark[4] })
  end
  for line, target in pairs(targets) do
    if target.hunk ~= nil and target.hunk == review.current then
      vim.api.nvim_buf_set_extmark(review.buffer, namespace, line - 1, 0, { line_hl_group = "PhenixReviewCurrent" })
    end
  end
  local seen = 0
  for _, key in ipairs(review.keys) do seen = seen + (review.record.viewed[key] and 1 or 0) end
  vim.wo[review.windows.panel][0].winbar = ("%%#Title# %s%%#WinBar# · %d/%d seen%%=g? help ")
    :format(review.change.name:gsub("%%", "%%%%"), seen, #review.hunks)
end

local function line_of(review, wanted)
  for line = 1, vim.api.nvim_buf_line_count(review.buffer) do
    local target = review.targets[line]
    if target ~= nil and target.hunk == wanted then return line end
  end
end

-- Code ----------------------------------------------------------------------

local function side_of(review, buffer)
  local file = review.path and review.files[review.path]
  return file and (file.new == buffer and "new" or file.old == buffer and "old") or nil
end

local function decorate(review)
  local file = review.path and review.files[review.path]
  if file == nil then return end
  local function mark(buffer, first, last, text, highlight)
    local count = vim.api.nvim_buf_line_count(buffer)
    if first < 1 or first > count then return end
    vim.api.nvim_buf_set_extmark(buffer, namespace, first - 1, 0, {
      virt_text = { { "  ● " .. text:gsub("%s+", " "), highlight } }, hl_mode = "combine",
    })
    for line = first, math.min(last, count) do
      vim.api.nvim_buf_set_extmark(buffer, namespace, line - 1, 0, { sign_text = "▎", sign_hl_group = highlight })
    end
  end
  for _, buffer in pairs(file) do vim.api.nvim_buf_clear_namespace(buffer, namespace, 0, -1) end
  for _, finding in ipairs(review.change.findings) do
    local path, line = finding.text:match("^([^\n]-):(%d+)")
    if finding.open and finding.commit == review.change.commit and path == review.path then
      mark(file.new, tonumber(line), tonumber(line), finding.id .. " " .. finding.text:gsub("^[^%s]*%s*", ""),
        "PhenixReviewFinding")
    end
  end
  for _, note in ipairs(review.record.notes) do
    if note.path == review.path and note.commit == review.change.commit then
      mark(file[note.side], note.first, note.last, note.text, "PhenixReviewNote")
    end
  end
end

-- Mark changed lines that go on beyond the edge of the window, whether or not the
-- part out of sight is what changed.
local function mark_cut(review)
  local file = review.path and review.files[review.path]
  if file == nil then return end
  for side, buffer in pairs(file) do
    vim.api.nvim_buf_clear_namespace(buffer, cut_namespace, 0, -1)
    local info = vim.fn.getwininfo(review.windows[side])[1]
    local view = vim.api.nvim_win_call(review.windows[side], vim.fn.winsaveview)
    local edge = info.width - info.textoff + view.leftcol
    local function check(line)
      local text = vim.api.nvim_buf_get_lines(buffer, line - 1, line, false)[1]
      if text == nil then return end
      local width = vim.api.nvim_win_call(review.windows[side], function() return vim.fn.strdisplaywidth(text) end)
      if width > edge then
        -- The mark itself covers some columns, too.
        local hidden = width - edge + #tostring(width - edge) + 4
        vim.api.nvim_buf_set_extmark(buffer, cut_namespace, line - 1, 0, {
          virt_text = { { (" +%d ›"):format(hidden), "PhenixReviewCut" } },
          virt_text_pos = "right_align", priority = 5000,
        })
      end
    end
    for _, hunk in ipairs(review.wrap and {} or review.hunks) do
      if hunk.path == review.path then
        for _, line in ipairs(hunk.lines[side]) do check(line) end
        -- Git names no lines if an attribute calls the file binary.
        if #hunk.lines.old + #hunk.lines.new == 0 then
          for line = 1, vim.api.nvim_buf_line_count(buffer) do check(line) end
        end
      end
    end
  end
end

local function changed(review)
  save(review)
  decorate(review)
  render(review)
end

local function hunk_at(review, side, line)
  local found
  for index, hunk in ipairs(review.hunks) do
    if hunk.path == review.path then
      local range = hunk[side]
      if found == nil or line >= range[1] then found = index end
    end
  end
  return found
end

local map_keys

local function code_buffer(review, side, path)
  local commit = side == "old" and review.change.base or review.change.commit
  local buffer = vim.api.nvim_create_buf(false, true)
  vim.api.nvim_buf_set_lines(buffer, 0, -1, false, git.lines(review.change.project, commit, path))
  vim.api.nvim_buf_set_name(buffer, ("phenix://review/%d/%s/%s"):format(buffer, commit:sub(1, 8), path))
  vim.bo[buffer].bufhidden = "hide"
  vim.bo[buffer].modifiable = false
  -- Language servers ignore buffers that are no files. They could run build
  -- scripts that the agent wrote, so the user starts them with `gl`.
  local filetype = vim.filetype.match({ filename = path, buf = buffer })
  if filetype ~= nil then vim.bo[buffer].filetype = filetype end
  map_keys(review, buffer)
  return buffer
end

local function put(review, side, buffer)
  local win = review.windows[side]
  -- A hidden buffer would stay in the comparison.
  vim.api.nvim_win_call(win, function() vim.cmd.diffoff() end)
  vim.api.nvim_win_set_buf(win, buffer)
  vim.api.nvim_win_call(win, function() vim.cmd.diffthis() end)
  local name = side == "old" and "Before" or "After"
  if vim.bo[buffer].buftype == "" then name = "After, the agent's file" end
  local options = { number = true, relativenumber = false, wrap = review.wrap, signcolumn = "yes:1", list = true,
    -- Text may not hide beyond the edge.
    listchars = "tab:  ,extends:›,precedes:‹,nbsp:␣", foldcolumn = "0", spell = false,
    conceallevel = 0, statuscolumn = "",
    winbar = ("%%#Title# %s%%#WinBar# · %s"):format(name, (review.path:gsub("%%", "%%%%"))) }
  for option, value in pairs(options) do vim.wo[win][0][option] = value end
end

local function show_file(review, path)
  if review.path == path then return end
  review.files[path] = review.files[path]
    or { old = code_buffer(review, "old", path), new = code_buffer(review, "new", path) }
  review.path = path
  put(review, "old", review.files[path].old)
  put(review, "new", review.files[path].new)
  decorate(review)
  mark_cut(review)
end

---Show this line of the new side, and the old side beside it.
local function reveal(review, line)
  local win = review.windows.new
  line = math.max(1, math.min(line, vim.api.nvim_buf_line_count(vim.api.nvim_win_get_buf(win))))
  vim.api.nvim_win_set_cursor(win, { line, 0 })
  vim.api.nvim_win_call(win, function()
    vim.cmd("normal! zvzz")
    vim.cmd.syncbind()
  end)
end

function show(review, index, focus)
  local hunk = review.hunks[index]
  if hunk == nil then return end
  review.current = index
  show_file(review, hunk.path)
  reveal(review, hunk.at[2])
  render(review)
  if focus then
    vim.api.nvim_set_current_win(review.windows.new)
  end
  local target = review.targets[vim.api.nvim_win_get_cursor(review.windows.panel)[1]]
  if target == nil or target.hunk ~= index then
    vim.api.nvim_win_set_cursor(review.windows.panel, { line_of(review, index), 0 })
  end
end

-- Actions -------------------------------------------------------------------

-- The hunk under the cursor, in the panel or in the code.
local function here(review)
  local buffer = vim.api.nvim_get_current_buf()
  local line = vim.api.nvim_win_get_cursor(0)[1]
  if buffer == review.buffer then return (review.targets[line] or {}).hunk end
  local side = side_of(review, buffer)
  return side and hunk_at(review, side, line) or review.current
end

local function step(review, offset)
  local position = 0
  local current = here(review) or review.current
  for place, index in ipairs(review.order) do
    if index == current then position = place end
  end
  if offset > 0 and position > 0 then
    review.record.viewed[review.keys[review.order[position]]] = true
    save(review)
  end
  local index = review.order[position + offset]
  if index == nil then
    render(review)
    say(offset > 0 and "That was the last hunk. S sends your notes, A approves." or "This is the first hunk")
    return
  end
  show(review, index, vim.api.nvim_get_current_win() ~= review.windows.panel)
end

local function toggle_seen(review)
  local index = here(review)
  if index == nil then return end
  local key = review.keys[index]
  review.record.viewed[key] = not review.record.viewed[key] or nil
  changed(review)
end

local function go(review)
  local target = review.targets[vim.api.nvim_win_get_cursor(0)[1]]
  if target == nil then return end
  if target.hunk ~= nil then return show(review, target.hunk, true) end
  local path, line, commit
  if target.note ~= nil then
    path, line, commit = target.note.path, target.note.first, target.note.commit
  elseif target.finding ~= nil then
    path, line = target.finding.text:match("^([^\n]-):(%d+)")
    commit = target.finding.commit
  end
  if path == nil then return end
  for index, hunk in ipairs(review.hunks) do
    if hunk.path == path then
      show(review, index, true)
      if commit == review.change.commit then
        if target.note ~= nil and target.note.side == "old" then
          vim.api.nvim_set_current_win(review.windows.old)
          vim.api.nvim_win_set_cursor(0, { line, 0 })
          vim.cmd("normal! zvzz")
        else
          reveal(review, tonumber(line))
        end
      else
        say("It is about an earlier commit, so its lines may have moved")
      end
      return
    end
  end
  warn(path .. " is not part of this change")
end

local function edit_note(review, note, is_new)
  local buffer = vim.api.nvim_create_buf(false, true)
  vim.bo[buffer].bufhidden = "wipe"
  vim.bo[buffer].filetype = "markdown"
  vim.api.nvim_buf_set_lines(buffer, 0, -1, false, vim.split(note.text, "\n"))
  local win = vim.api.nvim_open_win(buffer, true, {
    relative = "cursor", row = 1, col = 0, width = math.min(72, vim.o.columns - 4), height = 5,
    style = "minimal", border = "rounded", title = " " .. vim.fn.strcharpart(record.place(note), 0, 60) .. " ",
    footer = " <CR> or <C-s> keeps it, q drops it ",
  })
  vim.wo[win][0].wrap, vim.wo[win][0].linebreak = true, true
  local function leave()
    vim.cmd.stopinsert()
    vim.api.nvim_win_close(win, true)
  end
  local function keep()
    note.text = vim.trim(table.concat(vim.api.nvim_buf_get_lines(buffer, 0, -1, false), "\n"))
    leave()
    if is_new and note.text ~= "" then table.insert(review.record.notes, note) end
    review.record.notes = vim.tbl_filter(function(item) return item.text ~= "" end, review.record.notes)
    changed(review)
  end
  vim.keymap.set("n", "<CR>", keep, { buf = buffer })
  vim.keymap.set({ "n", "i" }, "<C-s>", keep, { buf = buffer })
  vim.keymap.set("n", "q", leave, { buf = buffer })
  vim.cmd.startinsert({ bang = true })
end

local function write_note(review)
  local buffer = vim.api.nvim_get_current_buf()
  local first, last = vim.fn.line("v"), vim.fn.line(".")
  if first > last then first, last = last, first end
  if vim.fn.mode() ~= "n" then vim.cmd.normal({ vim.keycode("<Esc>"), bang = true }) end
  if buffer == review.buffer then
    local target = review.targets[vim.api.nvim_win_get_cursor(0)[1]] or {}
    if target.note ~= nil then return edit_note(review, target.note, false) end
    local about = target.about
    if target.hunk ~= nil then
      show(review, target.hunk, true)
      buffer, first, last = vim.api.nvim_get_current_buf(), vim.fn.line("."), vim.fn.line(".")
    else
      return edit_note(review, { text = "", about = about or "The whole change" }, true)
    end
  end
  local side = side_of(review, buffer)
  if side == nil then return end
  for _, note in ipairs(review.record.notes) do
    if note.path == review.path and note.side == side and note.commit == review.change.commit
      and note.first <= first and note.last >= last then
      return edit_note(review, note, false)
    end
  end
  edit_note(review, { text = "", path = review.path, side = side, first = first, last = last,
    commit = review.change.commit, code = vim.api.nvim_buf_get_lines(buffer, first - 1, last, false) }, true)
end

local function send(review)
  local change, notes = review.change, review.record.notes
  if #notes == 0 then return warn("Write a note with c first") end
  if change.reply == nil then
    vim.fn.setreg('"', record.message(("About branch %s:"):format(change.branch), notes))
    return say("No agent made this change. The notes are in the unnamed register")
  end
  local session, text = change.reply.session, record.message(change.reply.intro, notes)
  close(review)
  require("phenix_nvim.actions").load_session(session, function()
    record.write(change, { notes = {}, viewed = review.record.viewed, sent = change.commit })
    decided()
    require("phenix_nvim.runtime").prompt(session, { { kind = "text", text = text } }, function(_, problem)
      if problem == nil then return end
      -- They may not have reached the agent. New ones may exist by now.
      local kept = record.read(change)
      record.write(change, { notes = vim.list_extend(vim.deepcopy(notes), kept.notes), viewed = kept.viewed })
      decided()
      warn("The turn failed, so your notes are still in the review")
    end)
  end)
end

local function approve(review)
  local change = review.change
  if change.running then return warn("Somebody still works on this change") end
  if review.newer then return warn("The agent changed more since. Load it with R first") end
  local doubts = {}
  local unseen = 0
  for _, key in ipairs(review.keys) do unseen = unseen + (review.record.viewed[key] and 0 or 1) end
  if unseen > 0 then doubts[#doubts + 1] = ("You have not marked %d of %d hunks as seen."):format(unseen, #review.keys) end
  for _, check in ipairs(change.checks) do
    if not check.passed then doubts[#doubts + 1] = ("Check %s failed."):format(check.name) end
  end
  if #review.record.notes > 0 then doubts[#doubts + 1] = "You have notes that you did not send." end
  doubts[#doubts + 1] = ("Merge %s into your checkout?"):format(change.commit:sub(1, 12))
  if vim.fn.confirm(table.concat(doubts, "\n"), "&Merge\n&Cancel", 2) ~= 1 then return end
  local merged, problem = git.merge(change.project, change.commit)
  if not merged then return warn(problem) end
  record.forget(change)
  close(review)
  vim.cmd.checktime()
  decided()
  say("Merged " .. change.name)
end

local function discard(review)
  local change = review.change
  if change.reply == nil then return warn("This branch is not from an agent, so it is yours to delete") end
  if change.running then return warn("Somebody still works on this change") end
  if vim.fn.confirm(("Delete branch %s with the work of %s?"):format(change.branch, change.name),
    "&Delete\n&Cancel", 2) ~= 1 then return end
  local removed, problem = git.discard(change.project, change.branch, change.commit)
  if not removed then return warn(problem) end
  record.forget(change)
  close(review)
  decided()
  say(("Deleted. For now `git branch NAME %s` still brings it back"):format(change.commit:sub(1, 12)))
end

local function explain(review)
  local session = review.change.session
  if session == nil then return warn("No agent made this change") end
  if review.asked then return end
  local runtime = require("phenix_nvim.runtime")
  review.asked = true
  render(review)
  local function failed(problem)
    if problem == nil then return end
    review.asked = nil
    if reviews[review.tab] == review then render(review) end
    warn(problem.message or "The agent did not take the request")
  end
  local load = runtime.is_open(session) and runtime.activate_session or runtime.resume_session
  load(session, function(_, problem)
    if problem ~= nil then return failed(problem) end
    runtime.prompt(session, { { kind = "text", text = EXPLAIN } }, function(_, refused) failed(refused) end)
  end)
end

local function toggle_wrap(review)
  review.wrap = not review.wrap
  for _, side in ipairs({ "old", "new" }) do vim.wo[review.windows[side]][0].wrap = review.wrap end
  mark_cut(review)
end

-- The same text as a real file, so that language servers work on it.
local function open_real(review)
  local change = review.change
  local file = review.path and review.files[review.path]
  if file == nil or vim.bo[file.new].buftype == "" then return end
  local path = change.directory and vim.fs.joinpath(change.directory, review.path)
  if path == nil or vim.uv.fs_stat(path) == nil then return warn("The agent's file is no longer there") end
  if vim.fn.bufloaded(path) == 1 then return warn("You have the agent's file open already") end
  -- Compare before it becomes a buffer, because that starts the servers.
  if not vim.deep_equal(vim.fn.readfile(path), git.lines(change.project, change.commit, review.path)) then
    return warn("The agent's file differs from this commit by now")
  end
  local buffer = vim.fn.bufadd(path)
  vim.fn.bufload(buffer)
  vim.bo[buffer].modifiable = false
  map_keys(review, buffer)
  local view = vim.api.nvim_win_call(review.windows.new, vim.fn.winsaveview)
  file.new = buffer
  put(review, "new", buffer)
  if vim.bo[buffer].filetype == "" then
    vim.api.nvim_win_call(review.windows.new, function() vim.cmd.filetype("detect") end)
  end
  vim.api.nvim_win_call(review.windows.new, function() vim.fn.winrestview(view) end)
  decorate(review)
  mark_cut(review)
end

local function help()
  local buffer = vim.api.nvim_create_buf(false, true)
  vim.bo[buffer].bufhidden = "wipe"
  vim.api.nvim_buf_set_lines(buffer, 0, -1, false, HELP)
  local width = 0
  for _, line in ipairs(HELP) do width = math.max(width, #line) end
  local win = vim.api.nvim_open_win(buffer, true, { relative = "editor", style = "minimal", border = "rounded",
    title = " Review ", width = width, height = #HELP, row = 3, col = math.max(0, (vim.o.columns - width) / 2) })
  for _, lhs in ipairs({ "q", "<Esc>", "g?" }) do
    vim.keymap.set("n", lhs, function() vim.api.nvim_win_close(win, true) end, { buf = buffer, nowait = true })
  end
end

function map_keys(review, buffer)
  local function map(lhs, action, description, modes)
    vim.keymap.set(modes or "n", lhs, function() action(review) end,
      { buf = buffer, silent = true, nowait = true, desc = "Review: " .. description })
  end
  map("<Tab>", function() step(review, 1) end, "seen, next hunk")
  map("<S-Tab>", function() step(review, -1) end, "previous hunk")
  map("x", toggle_seen, "seen or not")
  map("c", write_note, "write a note", { "n", "x" })
  map("S", send, "send the notes to the agent")
  map("A", approve, "approve and merge")
  map("X", discard, "discard the branch")
  map("E", explain, "ask for an explanation")
  map("gw", toggle_wrap, "wrap long lines")
  map("gl", open_real, "use language servers")
  map("R", M.reload, "load what the agent did since")
  map("q", close, "close")
  map("g?", help, "help")
  if buffer == review.buffer then map("<CR>", go, "go there") end
end

-- The tab -------------------------------------------------------------------

---Read everything about the change from Git and arrange it.
---@return string? problem
local function load(review, change)
  local hunks, problem = git.hunks(change.project, change.base, change.commit)
  if hunks == nil then return problem end
  local explained
  if change.guide ~= nil and change.guide.commit ~= change.commit then
    -- Without that commit nothing counts as explained.
    explained = git.hunks(change.project, change.base, change.guide.commit) or {}
  end
  review.change, review.hunks, review.guide, review.newer = change, hunks, change.guide, nil
  review.record = record.read(change)
  review.segments, review.rest = guide.arrange(hunks, change.guide and change.guide.segments or {}, explained)
  review.keys = vim.tbl_map(function(hunk) return vim.fn.sha256(guide.content(hunk)) end, hunks)
  review.order = {}
  local listed = {}
  local lists = vim.tbl_map(function(segment) return segment.hunks end, review.segments)
  lists[#lists + 1] = review.rest
  for _, list in ipairs(lists) do
    for _, index in ipairs(list) do
      if not listed[index] then review.order[#review.order + 1] = index end
      listed[index] = true
    end
  end
end

local function drop_files(review)
  for _, file in pairs(review.files) do
    for _, buffer in pairs(file) do
      if vim.api.nvim_buf_is_valid(buffer) then
        -- Also the agent's files, which the user must not edit by accident.
        pcall(vim.api.nvim_buf_delete, buffer, { force = true })
      end
    end
  end
  review.files, review.path = {}, nil
end

local function forget(review)
  if reviews[review.tab] ~= review then return end
  reviews[review.tab] = nil
  drop_files(review)
  if vim.api.nvim_buf_is_valid(review.buffer) then vim.api.nvim_buf_delete(review.buffer, { force = true }) end
end

function close(review)
  if vim.api.nvim_tabpage_is_valid(review.tab) then
    if #vim.api.nvim_list_tabpages() == 1 then vim.cmd.tabnew() end
    if vim.api.nvim_tabpage_is_valid(review.tab) then
      vim.cmd.tabclose(vim.api.nvim_tabpage_get_number(review.tab))
    end
  end
  forget(review)
end

local function first_unseen(review)
  for _, index in ipairs(review.order) do
    if not review.record.viewed[review.keys[index]] then return index end
  end
  return review.order[1]
end

function M.reload(review)
  local change = review.newer or review.change
  -- Windows need a buffer while those of the old commit go.
  for _, side in ipairs({ "old", "new" }) do
    vim.api.nvim_win_set_buf(review.windows[side], vim.api.nvim_create_buf(false, true))
    vim.bo[vim.api.nvim_win_get_buf(review.windows[side])].bufhidden = "wipe"
  end
  drop_files(review)
  local problem = load(review, change)
  if problem ~= nil then return warn(problem) end
  review.asked = nil
  render(review)
  show(review, first_unseen(review), false)
end

---Take over what agents tell. Shown code changes only when the user asks.
function M.refresh()
  if next(reviews) == nil then return end
  for _, change in ipairs(changes.all()) do
    for _, review in pairs(reviews) do
      local own = review.change
      if own.branch == change.branch and own.project == change.project and not vim.deep_equal(own, change) then
        if own.commit ~= change.commit or own.base ~= change.base then
          review.newer = change
          own.running = change.running
        elseif not vim.deep_equal(own.guide, change.guide) then
          review.asked = nil
          if load(review, change) ~= nil then return end
        else
          review.change = change
        end
        decorate(review)
        render(review)
      end
    end
  end
end

local function create_windows(review)
  vim.cmd.tabnew()
  local empty = vim.api.nvim_get_current_buf()
  vim.bo[empty].bufhidden = "wipe"
  review.tab = vim.api.nvim_get_current_tabpage()
  review.buffer = vim.api.nvim_create_buf(false, true)
  vim.bo[review.buffer].filetype = "phenix-review"
  vim.bo[review.buffer].modifiable = false
  vim.api.nvim_buf_set_name(review.buffer, "phenix://review/" .. review.tab)
  local old = vim.api.nvim_get_current_win()
  local new = vim.api.nvim_open_win(empty, false, { split = "right", win = old })
  local narrow = vim.o.columns < 140
  local win = vim.api.nvim_open_win(review.buffer, true, { split = narrow and "above" or "left", win = -1,
    width = not narrow and WIDTH or nil, height = narrow and math.floor(vim.o.lines / 3) or nil })
  review.windows = { panel = win, old = old, new = new }
  for name, value in pairs({ number = false, relativenumber = false, signcolumn = "no", foldcolumn = "0",
    statuscolumn = "", wrap = true, linebreak = true, breakindent = true, cursorline = true, list = false,
    fillchars = "eob: ", winfixwidth = not narrow, winfixheight = narrow, spell = false }) do
    vim.wo[win][0][name] = value
  end
  vim.cmd("wincmd =")
end

local function watch(review)
  map_keys(review, review.buffer)
  -- Moving through the list shows the code of each hunk.
  vim.api.nvim_create_autocmd("CursorMoved", { group = group, buffer = review.buffer, callback = function()
    local target = review.targets[vim.api.nvim_win_get_cursor(0)[1]]
    if target ~= nil and target.hunk ~= nil and target.hunk ~= review.current then show(review, target.hunk) end
  end })
end

---@param change phenix.review.Change
function M.open(change)
  for _, review in pairs(reviews) do
    if review.change.branch == change.branch and review.change.project == change.project then
      vim.api.nvim_set_current_tabpage(review.tab)
      return
    end
  end
  local review = { files = {}, targets = {}, wrap = false }
  local problem = load(review, change)
  if problem ~= nil then return warn(problem) end
  if #review.hunks == 0 then return say(change.name .. " has no changes") end
  create_windows(review)
  reviews[review.tab] = review
  review.diffopt, vim.o.diffopt = vim.o.diffopt, DIFFOPT
  watch(review)
  render(review)
  show(review, first_unseen(review))
end

---@param branch? string else the user chooses among those of the agents
function M.start(branch)
  if branch ~= nil then
    for _, change in ipairs(changes.all()) do
      if change.branch == branch then return M.open(change) end
    end
    local change, problem = changes.from_branch(vim.fn.getcwd(), branch)
    if change == nil then return warn(problem) end
    return M.open(change)
  end
  changes.update(true, function()
    local waiting = changes.waiting()
    if #waiting == 0 then return say("No change waits for you. :PhenixReview BRANCH shows any branch") end
    if #waiting == 1 then return M.open(waiting[1]) end
    vim.ui.select(waiting, { prompt = "Review", format_item = function(change)
      return table.concat({ change.name, changes.OUTCOMES[change.outcome] }, " · ")
    end }, function(change) if change ~= nil then M.open(change) end end)
  end)
end

vim.api.nvim_create_autocmd("TabClosed", { group = group, callback = function()
  for tab, review in pairs(reviews) do
    if not vim.api.nvim_tabpage_is_valid(tab) then forget(review) end
  end
end })
vim.api.nvim_create_autocmd({ "WinScrolled", "WinResized" }, { group = group, callback = function()
  local review = reviews[vim.api.nvim_get_current_tabpage()]
  if review ~= nil then mark_cut(review) end
end })
-- `diffopt` is global, and other diffs are the user's.
vim.api.nvim_create_autocmd("TabLeave", { group = group, callback = function()
  local review = reviews[vim.api.nvim_get_current_tabpage()]
  if review ~= nil then vim.o.diffopt = review.diffopt end
end })
vim.api.nvim_create_autocmd("TabEnter", { group = group, callback = function()
  local review = reviews[vim.api.nvim_get_current_tabpage()]
  if review ~= nil then review.diffopt, vim.o.diffopt = vim.o.diffopt, DIFFOPT end
end })

return M
