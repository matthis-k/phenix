-- A change in a tab of its own, as one page from the first explained part to
-- what nobody explained. All of it comes from Git, at the commit that `A` merges.
local changes = require("phenix.review.changes")
local code = require("phenix.review.code")
local comment = require("phenix.review.comment")
local git = require("phenix.review.git")
local guide = require("phenix.review.guide")
local page = require("phenix.review.page")
local paint = require("phenix.review.paint")
local record = require("phenix.review.record")

local M = {}

---@class phenix.review.Review
---@field change phenix.review.Change
---@field hunks phenix.review.Hunk[]
---@field keys string[] what the user has seen is kept by these
---@field guide? table
---@field segments phenix.review.Segment[]
---@field rest integer[]
---@field order integer[] hunks as the page lists them
---@field record phenix.review.Record
---@field newer? phenix.review.Change what the agent did since
---@field asked? boolean
---@field tab integer
---@field window integer
---@field buffer integer
---@field rows phenix.review.Row[] by line
---@field lines table<string, integer[]> of the code, by path
---@field colors table<string, table> by path
---@field editor? table the open comment
---@field view? phenix.review.View the file that is open beside the page
---@field comment fun(refs: phenix.review.Ref[])

local EXPLAIN = "Explain your change for my review with the change-explain tool."
local HELP = {
  "<Tab>    the hunk is seen: fold it, go to the next one",
  "<S-Tab>  go to the previous hunk",
  "x        fold the hunk as seen, or show it again",
  "c        comment on the line, the selection or the part; while a",
  "         comment is open, add the lines to it; on a comment, change",
  "         it; an empty one is removed",
  "<CR>     on code: the whole file, before and after",
  "         on a comment or finding: go to its lines",
  "gl       the same file with language servers",
  "S        send the comments to the agent",
  "A        approve: merge this commit into your checkout",
  "X        discard: delete the branch",
  "E        ask the agent to explain the change",
  "R        load what the agent did since",
  "q        close; comments stay",
}

local namespace = vim.api.nvim_create_namespace("phenix-review")
local paint_namespace = vim.api.nvim_create_namespace("phenix-review-paint")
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

local close

-- Page ----------------------------------------------------------------------

-- Color the code of one file, or of all that are ready.
local function color(review, path)
  local spanned = { ["+"] = "PhenixReviewAddedText", ["-"] = "PhenixReviewRemovedText" }
  local differs, counted = {}, {}
  local lines = {}
  for own, list in pairs(review.lines) do
    if path == nil or path == own then vim.list_extend(lines, list) end
  end
  for _, line in ipairs(lines) do
    local row = review.rows[line]
    local colors = review.colors[review.hunks[row.hunk].path]
    if colors and row.sign ~= nil then
      local side = row.sign == "-" and "old" or "new"
      vim.api.nvim_buf_clear_namespace(review.buffer, paint_namespace, line - 1, line)
      for _, span in ipairs(colors[side][row[side]] or {}) do
        -- Many themes make comments too dark for a colored background.
        local readable = row.sign ~= " " and vim.startswith(span[3], "@comment")
        vim.api.nvim_buf_set_extmark(review.buffer, paint_namespace, line - 1, math.min(span[1], #row.text),
          { end_col = math.min(span[2], #row.text), hl_group = readable and "PhenixReviewComment" or span[3], priority = 110 })
      end
      if colors.difference ~= nil and row.sign ~= " " then
        counted[row.hunk] = true
        local spans = colors.difference[side][row[side]]
        differs[row.hunk] = differs[row.hunk] or spans ~= nil
        for _, span in ipairs(spans or {}) do
          vim.api.nvim_buf_set_extmark(review.buffer, paint_namespace, line - 1, math.min(span[1], #row.text),
            { end_col = math.min(span[2], #row.text), hl_group = spanned[row.sign], priority = 120 })
        end
      end
    end
  end
  for _, line in ipairs(lines) do
    local row = review.rows[line]
    if row.head and counted[row.hunk] and not differs[row.hunk] then
      vim.api.nvim_buf_clear_namespace(review.buffer, paint_namespace, line - 1, line)
      vim.api.nvim_buf_set_extmark(review.buffer, paint_namespace, line - 1, 0, { virt_text = {
        { "  difftastic: only spaces or line breaks", "PhenixReviewDim" } } })
    end
  end
end

local function line_of(review, id)
  for line, row in ipairs(review.rows) do
    if row.id == id then return line end
  end
end

local function render(review)
  local win, old = review.window, review.rows
  local scroll = vim.api.nvim_win_call(win, vim.fn.winsaveview)
  review.rows = page.compose(review, vim.api.nvim_win_get_width(win))
  page.rows_of[review.buffer] = review.rows
  review.lines = {}
  for line, row in ipairs(review.rows) do
    if row.hunk ~= nil then
      local path = review.hunks[row.hunk].path
      review.lines[path] = review.lines[path] or {}
      table.insert(review.lines[path], line)
    end
  end
  vim.bo[review.buffer].modifiable = true
  vim.api.nvim_buf_set_lines(review.buffer, 0, -1, false, vim.tbl_map(function(row) return row.text end, review.rows))
  vim.bo[review.buffer].modifiable = false
  vim.api.nvim_buf_clear_namespace(review.buffer, namespace, 0, -1)
  vim.api.nvim_buf_clear_namespace(review.buffer, paint_namespace, 0, -1)
  local lines = { ["+"] = "PhenixReviewAdded", ["-"] = "PhenixReviewRemoved", [" "] = "PhenixReviewCode" }
  for line, row in ipairs(review.rows) do
    for _, mark in ipairs(row.marks) do
      vim.api.nvim_buf_set_extmark(review.buffer, namespace, line - 1, mark[1], { end_col = mark[2], hl_group = mark[3] })
    end
    local whole = row.head and "PhenixReviewHead" or lines[row.sign]
    if whole ~= nil then
      -- `line_hl_group` would cover the marks of difftastic.
      vim.api.nvim_buf_set_extmark(review.buffer, namespace, line - 1, 0,
        { end_row = line, end_col = 0, strict = false, hl_group = whole, hl_eol = true, priority = 50 })
    end
  end
  color(review)
  -- The cursor stays on what it was on.
  local row = old and old[scroll.lnum]
  local line = row and (line_of(review, row.id) or row.hunk and line_of(review, "hunk:" .. row.hunk))
  if line ~= nil then
    scroll.topline = math.max(1, scroll.topline + line - scroll.lnum)
    scroll.lnum = line
    vim.api.nvim_win_call(win, function() vim.fn.winrestview(scroll) end)
  end
  local seen = 0
  for _, key in ipairs(review.keys) do seen = seen + (review.record.viewed[key] and 1 or 0) end
  vim.wo[win][0].winbar = ("%%#Title# %s%%#WinBar# · %d/%d seen%%=g? help ")
    :format(review.change.name:gsub("%%", "%%%%"), seen, #review.hunks)
end

local function changed(review)
  save(review)
  render(review)
  if review.view ~= nil then code.refresh(review.view) end
end

-- Go to a hunk. Its explanation is on the screen too if it is the first one.
local function show(review, index)
  local line = line_of(review, "hunk:" .. index)
  if line == nil then return end
  local top = line
  while top > 1 and review.rows[top - 1].about == review.rows[line].about and not review.rows[top].part
    and review.rows[top - 1].hunk == nil and review.rows[top - 1].to == nil and review.rows[top - 1].note == nil do
    top = top - 1
  end
  vim.api.nvim_win_call(review.window, function()
    vim.fn.winrestview({ lnum = line, col = 0, topline = top })
    -- A long explanation must not push the hunk off the screen.
    vim.api.nvim_win_set_cursor(0, { line, 0 })
  end)
end

-- Actions -------------------------------------------------------------------

local function row_here(review)
  return review.rows[vim.api.nvim_win_get_cursor(review.window)[1]] or {}
end

local function step(review, offset)
  local cursor = vim.api.nvim_win_get_cursor(review.window)[1]
  local current = row_here(review).hunk
  if offset > 0 and current ~= nil then
    review.record.viewed[review.keys[current]] = true
    changed(review)
    cursor = line_of(review, "hunk:" .. current)
  end
  local last = offset > 0 and #review.rows or 1
  for line = cursor + offset, last, offset do
    local row = review.rows[line]
    local seen = row.head and review.record.viewed[review.keys[row.hunk]]
    if row.head and row.hunk ~= current and not (offset > 0 and seen) then return show(review, row.hunk) end
  end
  for _, key in ipairs(review.keys) do
    if not review.record.viewed[key] then
      return say(offset > 0 and "Further up are hunks that you have not seen" or "This is the first hunk")
    end
  end
  say("You have seen every hunk. S sends your comments, A approves.")
end

local function toggle_seen(review)
  local index = row_here(review).hunk
  if index == nil then return end
  local key = review.keys[index]
  review.record.viewed[key] = not review.record.viewed[key] or nil
  changed(review)
end

---The selected code as references, one for each hunk and side. Lines that are the
---same on both sides count as after.
---@return phenix.review.Ref[]
local function selection(review, first, last)
  local refs, by_place = {}, {}
  for line = first, last do
    local row = review.rows[line]
    if row.sign ~= nil then
      local side = row.sign == "-" and "old" or "new"
      local ref = by_place[side .. row.hunk]
      if ref == nil then
        ref = { path = review.hunks[row.hunk].path, side = side, first = row[side], commit = review.change.commit, code = {} }
        by_place[side .. row.hunk], refs[#refs + 1] = ref, ref
      end
      ref.last = row[side]
      ref.code[#ref.code + 1] = row.text
    end
  end
  return refs
end

local function edit(review, note, refs)
  comment.write(review, note, refs, function(kept)
    local others = vim.tbl_filter(function(item) return item.id ~= kept.id end, review.record.notes)
    if kept.text == "" then
      review.record.notes = others
    elseif #others == #review.record.notes then
      table.insert(review.record.notes, kept)
    else
      for index, item in ipairs(review.record.notes) do
        if item.id == kept.id then review.record.notes[index] = kept end
      end
    end
    changed(review)
  end)
end

local function start_comment(review, refs, about)
  edit(review, { id = tostring(vim.uv.hrtime()), text = "", about = about, refs = {} }, refs)
end

local function write_comment(review)
  local first, last = vim.fn.line("v"), vim.fn.line(".")
  if first > last then first, last = last, first end
  if vim.fn.mode() ~= "n" then vim.cmd.normal({ vim.keycode("<Esc>"), bang = true }) end
  local row = review.rows[last]
  if first == last and row.note ~= nil and review.editor == nil then
    return edit(review, vim.deepcopy(row.note), {})
  end
  start_comment(review, selection(review, first, last), row.about or comment.WHOLE)
end

---Go to lines of the change, wherever they are on the page.
local function go_to(review, path, side, number)
  for index, hunk in ipairs(review.hunks) do
    if comment.covers({ path = path, side = side, first = number }, hunk) then
      if review.record.viewed[review.keys[index]] then
        review.record.viewed[review.keys[index]] = nil
        changed(review)
      end
      for line, row in ipairs(review.rows) do
        if row.hunk == index and row[side] == number and (side == "old") == (row.sign == "-") then
          vim.cmd("normal! m'")
          return vim.api.nvim_win_set_cursor(review.window, { line, 0 })
        end
      end
    end
  end
  -- A comment can be on lines around the hunks, too.
  code.open(review, path, side, number)
end

local function open_code(review, servers)
  local row = row_here(review)
  if row.hunk == nil then return end
  local hunk = review.hunks[row.hunk]
  local side = row.sign == "-" and "old" or "new"
  code.open(review, hunk.path, side, row[side] or hunk.at[2], servers)
end

local function go(review)
  local row = row_here(review)
  if row.hunk ~= nil then return open_code(review) end
  if row.to ~= nil then return show(review, row.to) end
  local ref = row.note and row.note.refs[1]
  if row.finding ~= nil then
    local path, line = row.finding.text:match("^([^\n]-):(%d+)")
    if path ~= nil and git.commit(review.change.project, row.finding.commit) ~= nil then
      ref = { path = path, side = "new", first = tonumber(line), commit = row.finding.commit }
    end
  end
  if ref == nil then return end
  if ref.commit ~= review.change.commit then return say("It is about an earlier commit, so its lines may have moved") end
  go_to(review, ref.path, ref.side, ref.first)
end

local function send(review)
  local change, notes = review.change, review.record.notes
  if #notes == 0 then return warn("Write a comment with c first") end
  if change.reply == nil then
    vim.fn.setreg('"', comment.message(("About branch %s:"):format(change.branch), notes))
    return say("No agent made this change. The comments are in the unnamed register")
  end
  local session, text = change.reply.session, comment.message(change.reply.intro, notes)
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
      warn("The turn failed, so your comments are still in the review")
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
  if #review.record.notes > 0 then doubts[#doubts + 1] = "You have comments that you did not send." end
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

local function map_keys(review)
  local function map(lhs, action, description, modes)
    vim.keymap.set(modes or "n", lhs, function() action(review) end,
      { buf = review.buffer, silent = true, nowait = true, desc = "Review: " .. description })
  end
  map("<Tab>", function() step(review, 1) end, "seen, next hunk")
  map("<S-Tab>", function() step(review, -1) end, "previous hunk")
  map("x", toggle_seen, "seen or not")
  map("c", write_comment, "comment on these lines", { "n", "x" })
  map("<CR>", go, "open the file, or go to the lines")
  map("gl", function() open_code(review, true) end, "open the file with language servers")
  map("S", send, "send the comments to the agent")
  map("A", approve, "approve and merge")
  map("X", discard, "discard the branch")
  map("E", explain, "ask for an explanation")
  map("R", M.reload, "load what the agent did since")
  map("q", close, "close")
  map("g?", help, "help")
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

local function start_paint(review)
  paint.start(review, function(path) color(review, path) end)
end

local function forget(review)
  if reviews[review.tab] ~= review then return end
  reviews[review.tab] = nil
  page.rows_of[review.buffer] = nil
  if review.view ~= nil then code.close(review.view) end
  if vim.api.nvim_buf_is_valid(review.buffer) then vim.api.nvim_buf_delete(review.buffer, { force = true }) end
end

function close(review)
  if review.view ~= nil then code.close(review.view) end
  if vim.api.nvim_tabpage_is_valid(review.tab) then
    if #vim.api.nvim_list_tabpages() == 1 then vim.cmd.tabnew() end
    if vim.api.nvim_tabpage_is_valid(review.tab) then
      vim.cmd.tabclose(vim.api.nvim_tabpage_get_number(review.tab))
    end
  end
  forget(review)
end

local function show_first(review)
  for _, index in ipairs(review.order) do
    if not review.record.viewed[review.keys[index]] then
      -- The first hunk has the summary of the whole change above it.
      if index ~= review.order[1] then return show(review, index) end
      return vim.api.nvim_win_set_cursor(review.window, { line_of(review, "hunk:" .. index), 0 })
    end
  end
end

function M.reload(review)
  if review.editor ~= nil and vim.api.nvim_win_is_valid(review.editor.win) then
    return warn("Finish your comment first. Its lines are of this commit")
  end
  if review.view ~= nil then code.close(review.view) end
  local problem = load(review, review.newer or review.change)
  if problem ~= nil then return warn(problem) end
  review.asked = nil
  render(review)
  show_first(review)
  start_paint(review)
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
        render(review)
      end
    end
  end
end

local function create_window(review)
  vim.cmd.tabnew()
  vim.bo.bufhidden = "wipe"
  review.tab, review.window = vim.api.nvim_get_current_tabpage(), vim.api.nvim_get_current_win()
  review.buffer = vim.api.nvim_create_buf(false, true)
  vim.bo[review.buffer].filetype = "phenix-review"
  vim.bo[review.buffer].modifiable = false
  vim.bo[review.buffer].tabstop = 4
  vim.api.nvim_buf_set_name(review.buffer, "phenix://review/" .. review.tab)
  vim.api.nvim_win_set_buf(review.window, review.buffer)
  for name, value in pairs({ number = false, relativenumber = false, signcolumn = "no", foldcolumn = "0",
    statuscolumn = "%!v:lua.require'phenix.review.page'.column()", wrap = true, linebreak = false, breakindent = true,
    -- A change of spaces must be visible.
    cursorline = true, list = true, listchars = "tab:→ ,trail:·,nbsp:␣", conceallevel = 0, spell = false,
    foldenable = false, fillchars = "eob: ", scrolloff = 3 }) do
    vim.wo[review.window][0][name] = value
  end
end

---@param change phenix.review.Change
function M.open(change)
  for _, review in pairs(reviews) do
    if review.change.branch == change.branch and review.change.project == change.project then
      vim.api.nvim_set_current_tabpage(review.tab)
      return
    end
  end
  local review = { colors = {} }
  local problem = load(review, change)
  if problem ~= nil then return warn(problem) end
  if #review.hunks == 0 then return say(change.name .. " has no changes") end
  review.comment = function(refs)
    local about = comment.WHOLE
    for _, row in ipairs(review.rows) do
      if row.hunk ~= nil and comment.covers(refs[1], review.hunks[row.hunk]) then
        about = row.about
        break
      end
    end
    start_comment(review, refs, about)
  end
  create_window(review)
  reviews[review.tab] = review
  map_keys(review)
  render(review)
  show_first(review)
  start_paint(review)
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
-- The width of the prose depends on the window.
vim.api.nvim_create_autocmd("WinResized", { group = group, callback = function()
  local review = reviews[vim.api.nvim_get_current_tabpage()]
  if review ~= nil and vim.list_contains(vim.v.event.windows, review.window) then render(review) end
end })

return M
