-- A change in a tab of its own, as one page from the first explained part to
-- what nobody explained. All of it comes from Git, at the commit that `A` merges.
local changes = require("phenix.review.changes")
local code = require("phenix.review.code")
local comment = require("phenix.review.comment")
local explain_diff = require("phenix.review.explain")
local git = require("phenix.review.git")
local guide = require("phenix.review.guide")
local message = require("phenix.review.message")
local page = require("phenix.review.page")
local paint = require("phenix.review.paint")
local record = require("phenix.review.record")
local remarks = require("phenix.review.remarks")
local sides = require("phenix.review.sides")
local sources = require("phenix.review.sources")

local M = {}

---@class phenix.review.Review
---@field change phenix.review.Change
---@field hunks phenix.review.Hunk[]
---@field uncut phenix.review.Hunk[] as Git has them
---@field whole integer[] for each hunk the one there that it is a part of
---@field keys string[] what the user has seen is kept by these
---@field guide? table
---@field segments phenix.review.Segment[]
---@field rest integer[]
---@field order integer[] hunks as the page lists them
---@field record phenix.review.Record
---@field newer? phenix.review.Change what the agent did since
---@field loaded? phenix.review.Hunk[] the hunks that the page still shows
---@field folds phenix.review.Fold[] where the page has them now
---@field closed table<string, boolean> which of them are closed, by key; the others are if the user has seen them
---@field asked? string who explains or reviews it now
---@field chat boolean whether the plugin is there that an agent needs
---@field stacked? boolean both sides of a hunk below each other, although there is room
---@field fits? boolean whether there is room for two sides
---@field tab integer
---@field window integer
---@field buffer integer
---@field rows phenix.review.Row[] by line
---@field colors table<string, table> by path
---@field editor? table the open comment
---@field view? phenix.review.View the file that is open beside the page
---@field comment fun(refs: phenix.review.Ref[])

local HELP = {
  "<Tab>    the hunk is seen: close its fold, go to the next one",
  "<S-Tab>  go to the previous hunk",
  "x        the hunk is seen, or not; on a finding, dismiss it, or not",
  "za       close or open a hunk or a part, zM all, zR none",
  "c        comment on the line, the selection or the part; while a",
  "         comment is open, add the lines to it; on a comment, change",
  "         it; an empty one is removed; on a finding, make it your comment",
  "<CR>     on code: the whole file, before and after",
  "         on a comment or finding: go to its lines",
  "gl       the same file with language servers",
  "s        before and after side by side, or below each other; side by",
  "         side, c is about the side that has the cursor",
  "S        send the comments to the agent, or copy them",
  "A        approve: merge this commit into your checkout",
  "X        discard: delete the branch",
  "<leader>pe",
  "         let an agent explain the change; choose its model and effort",
  "<leader>pr",
  "         let an agent review the change; its findings stay with you until",
  "         you make a comment of one",
  "R        load what changed since",
  "q        close; comments stay",
}

local namespace = vim.api.nvim_create_namespace("phenix-review")
local group = vim.api.nvim_create_augroup("phenix-review-view", { clear = true })
---@type table<integer, phenix.review.Review> by tab
local reviews = {}
-- The user's choice, for every review.
local stacked = false

local function say(text, level)
  vim.notify(text, level or vim.log.levels.INFO, { title = "Review" })
end

local function warn(text) say(text, vim.log.levels.WARN) end

local function save(review) record.write(review.change, review.record) end

local function decided()
  vim.api.nvim_exec_autocmds("User", { pattern = "PhenixReviewDecided", modeline = false })
end

local close, load, show_first

-- Page ----------------------------------------------------------------------

local LINES = { ["+"] = "PhenixReviewAdded", ["-"] = "PhenixReviewRemoved", [" "] = "PhenixReviewCode" }
local WORDS = { ["+"] = "PhenixReviewAddedText", ["-"] = "PhenixReviewRemovedText" }

-- Whether difftastic compared this hunk and found nothing in it.
local function only_layout(review, index)
  local hunk = review.hunks[index]
  local difference = (review.colors[hunk.path] or {}).difference
  if difference == nil or hunk.added + hunk.removed == 0 then return false end
  for side, lines in pairs(hunk.lines) do
    for _, line in ipairs(lines) do
      if difference[side][line] ~= nil then return false end
    end
  end
  return true
end

---The colors of a line of the page.
---@param add fun(first: integer, last: integer, highlight: string, priority: integer)
---@return string? whole highlight of the line, string? note behind it
function M.colors(review, line, add)
  local row = review.rows[line]
  if row == nil then return end
  for _, mark in ipairs(row.marks) do add(mark[1], mark[2], mark[3], 100) end
  if row.head then
    return "PhenixReviewHead", only_layout(review, row.hunk) and "  difftastic: only spaces or line breaks" or nil
  end
  local colors = review.colors[review.hunks[row.hunk or 0] and review.hunks[row.hunk].path] or {}
  local function code(side, sign, number, place)
    for _, span in ipairs(colors[side] and colors[side][number] or {}) do
      -- Many themes make comments too dark for a colored background.
      local comments = sign ~= " " and vim.startswith(span[3], "@comment")
      place(span, comments and "PhenixReviewComment" or span[3], 110)
    end
    if sign ~= " " and colors.words ~= nil then
      for _, span in ipairs(colors.words[side][number] or {}) do place(span, WORDS[sign], 120) end
    end
  end
  if row.sign ~= nil then
    local side = page.side(row, 0)
    code(side, row.sign, row[side], function(span, highlight, priority) add(span[1], span[2], highlight, priority) end)
    return LINES[row.sign]
  elseif row.cells ~= nil then
    for side, cell in pairs(row.cells) do
      code(side, cell.sign, cell.number, function(span, highlight, priority)
        local first, last = sides.place(cell, span[1], span[2])
        if first ~= nil then add(first, last, highlight, priority) end
      end)
    end
    local old, new = row.cells.old, row.cells.new
    add(0, row.middle, LINES[old and old.sign or " "], 60)
    return LINES[new and new.sign or " "]
  end
end

---The page in this window.
---@return phenix.review.Review?
function M.at(win)
  for _, review in pairs(reviews) do
    if review.window == win and vim.api.nvim_win_get_buf(win) == review.buffer then return review end
  end
end

-- Only the lines on the screen get colors, because a large change has thousands.
vim.api.nvim_set_decoration_provider(namespace, {
  on_win = function(_, win) return M.at(win) ~= nil end,
  on_line = function(_, win, buffer, line)
    local review = assert(M.at(win))
    local row = review.rows[line + 1]
    if row == nil then return end
    local whole, note = M.colors(review, line + 1, function(first, last, highlight, priority)
      vim.api.nvim_buf_set_extmark(buffer, namespace, line, math.min(first, #row.text),
        { end_col = math.min(last, #row.text), hl_group = highlight, priority = priority, ephemeral = true })
    end)
    if whole ~= nil then
      -- `line_hl_group` would cover the marks of difftastic.
      vim.api.nvim_buf_set_extmark(buffer, namespace, line, 0, { end_row = line + 1, end_col = 0, strict = false,
        hl_group = whole, hl_eol = true, priority = 50, ephemeral = true })
    end
    if note ~= nil then
      vim.api.nvim_buf_set_extmark(buffer, namespace, line, 0,
        { virt_text = { { note, "PhenixReviewDim" } }, hl_mode = "combine", ephemeral = true })
    end
  end,
})

local function line_of(review, id)
  for line, row in ipairs(review.rows) do
    if row.id == id then return line end
  end
end

-- Everything in a part, and every hunk in it, is a fold like in any file.
local function read_folds(review)
  -- A closed part hides whether its hunks are closed. They follow it in the list.
  for _, fold in ipairs(review.folds or {}) do
    review.closed[fold.key] = vim.fn.foldclosed(fold.first) ~= -1
    if fold.part and review.closed[fold.key] then vim.cmd.foldopen({ range = { fold.first } }) end
  end
end

local function make_folds(review)
  review.folds = page.folds(review)
  vim.cmd("normal! zE")
  -- A new fold is closed and takes in those that are there.
  for index = #review.folds, 1, -1 do
    local fold = review.folds[index]
    vim.cmd.fold({ range = { fold.first, fold.last } })
    local closed = review.closed[fold.key]
    if closed == nil then closed = fold.seen end
    if not closed then vim.cmd.foldopen({ range = { fold.first } }) end
  end
end

-- Where a line of the old page is now. Hunks may be cut and in another order.
local function moved(review, before, old, number)
  local row = old[number]
  if row.hunk == nil then return line_of(review, row.id) end
  local code, path = row.head and old[number + 1] or row, before[row.hunk].path
  local head
  for line, other in ipairs(review.rows) do
    if other.head then
      head = line
      -- It may have no lines.
      if code.hunk ~= row.hunk and review.hunks[other.hunk].path == path then return line end
    elseif other.hunk ~= nil and review.hunks[other.hunk].path == path
      and (code.new and code.new == other.new or code.old and code.old == other.old) then
      return row.head and head or line
    end
  end
end

---@param folds? table<string, boolean> which ones to close or open
local function render(review, folds)
  local win, old, before = review.window, review.rows, review.loaded
  vim.api.nvim_win_call(win, function() read_folds(review) end)
  if review.loaded then
    -- What is new must not hide in a part that was closed.
    for key in pairs(review.closed) do
      if vim.startswith(key, "part:") then review.closed[key] = nil end
    end
    review.loaded = nil
  end
  review.closed = vim.tbl_extend("force", review.closed, folds or {})
  local scroll = vim.api.nvim_win_call(win, vim.fn.winsaveview)
  review.stacked = stacked
  review.rows, review.fits = page.compose(review, vim.api.nvim_win_get_width(win))
  page.rows_of[review.buffer] = review.rows
  vim.bo[review.buffer].modifiable = true
  vim.api.nvim_buf_set_lines(review.buffer, 0, -1, false, vim.tbl_map(function(row) return row.text end, review.rows))
  vim.bo[review.buffer].modifiable = false
  vim.api.nvim_win_call(win, function() make_folds(review) end)
  -- The cursor stays on what it was on.
  local row = old and old[scroll.lnum]
  local line = row and before and moved(review, before, old, scroll.lnum)
    or row and not before and (line_of(review, row.id) or row.hunk and line_of(review, "hunk:" .. row.hunk))
  if line ~= nil then
    -- At the top, what is new above it shows.
    if scroll.topline > 1 then scroll.topline = math.max(1, scroll.topline + line - scroll.lnum) end
    scroll.lnum = line
    vim.api.nvim_win_call(win, function() vim.fn.winrestview(scroll) end)
  end
  vim.wo[win][0].winbar = page.bar(review)
end

local function changed(review, folds)
  save(review)
  render(review, folds)
  if review.view ~= nil then code.refresh(review.view) end
end

-- Where the code of the right side begins. Its number and sign are before it.
local function right(row)
  return row.cells.new and row.cells.new.at or row.middle
end

local function put_cursor(review, line)
  vim.api.nvim_win_set_cursor(review.window, { line, 0 })
  -- The next key down goes to what is there now, and not to what was before.
  local row = review.rows[line + 1]
  if row ~= nil and row.cells ~= nil then
    local column = vim.fn.strdisplaywidth(row.text:sub(1, right(row)))
    vim.api.nvim_win_call(review.window, function() vim.fn.winrestview({ curswant = column }) end)
  end
end

local function key_of(hunk) return vim.fn.sha256(guide.content(hunk)) end

---Note whether the user has seen a hunk. Its fold follows, and so does the part once
---nothing in it is left to see.
local function set_seen(review, index, seen)
  local key = review.keys[index]
  review.record.viewed[key] = seen or nil
  -- Another explanation may cut the hunk in other places, or not at all.
  local whole, all = review.whole[index], true
  for other, from in ipairs(review.whole) do
    all = all and (from ~= whole or review.record.viewed[review.keys[other]] == true)
  end
  review.record.viewed[key_of(review.uncut[whole])] = all or nil
  local folds = { [key] = seen }
  for _, fold in ipairs(page.folds(review)) do
    if fold.part and vim.list_contains(fold.hunks, index) then folds[fold.key] = fold.seen end
  end
  changed(review, folds)
end

-- Go to a hunk. Its explanation is on the screen too if it is the first one.
local function show(review, index)
  local line = line_of(review, "hunk:" .. index)
  if line == nil then return end
  local top = line
  while top > 1 and review.rows[top - 1].about == review.rows[line].about and not review.rows[top].part
    and review.rows[top - 1].hunk == nil and review.rows[top - 1].to == nil and review.rows[top - 1].note == nil
    and review.rows[top - 1].remark == nil do
    top = top - 1
  end
  vim.api.nvim_win_call(review.window, function()
    -- The part must be open, but the hunk may stay closed.
    local closed = vim.fn.foldclosed(line)
    if closed ~= -1 and closed < line then vim.cmd.foldopen({ range = { line } }) end
    vim.fn.winrestview({ lnum = line, col = 0, topline = top })
    -- A long explanation must not push the hunk off the screen.
    put_cursor(review, line)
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
    set_seen(review, current, true)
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
  local remark = row_here(review).remark
  if remark ~= nil then
    remark.done = remark.done == nil and "dismissed" or nil
    return changed(review)
  end
  local index = row_here(review).hunk
  if index == nil then return end
  set_seen(review, index, not review.record.viewed[review.keys[index]])
end

local function toggle_sides(review)
  if not review.fits then return say("The window is too narrow for two sides") end
  stacked = not stacked
  render(review)
end

-- The line with the name of the file stands for its hunk. A long one is only
-- named, unless nobody can look it up.
local function whole_hunk(review, hunk)
  local side = hunk.new[2] == 0 and hunk.old[2] > 0 and "old" or "new"
  local ref = { path = side == "old" and hunk.from or hunk.path, side = side, commit = review.change.commit, code = {} }
  if hunk[side][2] == 0 then return ref end
  ref.first, ref.last = hunk[side][1], hunk[side][1] + hunk[side][2] - 1
  if hunk[side][2] <= 40 or review.change.texts ~= nil then
    for _, line in ipairs(git.code(hunk)) do
      if line[side] ~= nil then ref.code[#ref.code + 1] = line.text end
    end
  end
  return ref
end

---The selected code as references, one for each hunk and side. Two sides beside
---each other give only the one that has the cursor.
---@return phenix.review.Ref[]
local function selection(review, first, last, column)
  local refs, by_place = {}, {}
  local only = first == last and review.rows[first] or {}
  if only.head or only.to then return { whole_hunk(review, review.hunks[only.hunk or only.to]) } end
  -- What is on the other side counts only if this one has no change.
  local chosen = {}
  for line = first, last do
    local row = review.rows[line]
    if row.cells ~= nil then
      local side = page.side(row, column)
      local on_it = column < row.middle == (side == "old")
      if chosen[row.hunk] == nil or on_it and row.cells[side].sign ~= " " then chosen[row.hunk] = side end
    end
  end
  for line = first, last do
    local row = review.rows[line]
    local side = row.cells and chosen[row.hunk] or page.side(row, column)
    if side ~= nil and row[side] ~= nil then
      local ref = by_place[side .. row.hunk]
      if ref == nil then
        local hunk = review.hunks[row.hunk]
        ref = { path = side == "old" and hunk.from or hunk.path, side = side, first = row[side], commit = review.change.commit, code = {} }
        by_place[side .. row.hunk], refs[#refs + 1] = ref, ref
      end
      -- A long line can have several lines of the page.
      if ref.last ~= row[side] then ref.code[#ref.code + 1] = page.source(row, side) end
      ref.last = row[side]
    end
  end
  return refs
end

local function edit(review, note, refs)
  comment.write(review, note, refs, function(kept)
    for _, remark in ipairs(kept.remark and review.record.review and review.record.review.remarks or {}) do
      if remark.id == kept.remark then remark.done = kept.text ~= "" and "taken" or nil end
    end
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

-- A finding becomes a comment that the user can change before anybody gets it.
local function take_over(review, remark, about)
  for _, note in ipairs(review.record.notes) do
    if note.remark == remark.id then return edit(review, vim.deepcopy(note), {}) end
  end
  edit(review, { id = tostring(vim.uv.hrtime()), text = remarks.comment(remark), about = about,
    refs = { remark.ref }, remark = remark.id }, {})
end

local function start_comment(review, refs, about)
  edit(review, { id = tostring(vim.uv.hrtime()), text = "", about = about, refs = {} }, refs)
end

local function write_comment(review)
  local first, last, column = vim.fn.line("v"), vim.fn.line("."), vim.fn.col(".") - 1
  if first > last then first, last = last, first end
  if vim.fn.mode() ~= "n" then vim.cmd.normal({ vim.keycode("<Esc>"), bang = true }) end
  local row = review.rows[last]
  if first == last and row.note ~= nil and review.editor == nil then
    return edit(review, vim.deepcopy(row.note), {})
  end
  if first == last and row.remark ~= nil and review.editor == nil then
    return take_over(review, row.remark, row.about or comment.WHOLE)
  end
  start_comment(review, selection(review, first, last, column), row.about or comment.WHOLE)
end

---Go to lines of the change, wherever they are on the page.
local function go_to(review, path, side, number)
  for index, hunk in ipairs(review.hunks) do
    if comment.covers({ path = path, side = side, first = number }, hunk) then
      for line, row in ipairs(review.rows) do
        if row.hunk == index and (number == nil and row.head or number ~= nil and row[side] == number) then
          vim.cmd("normal! m'")
          vim.api.nvim_win_set_cursor(review.window, { line, side == "new" and row.cells and right(row) or 0 })
          return vim.cmd("normal! zv")
        end
      end
    end
  end
  -- A comment can be on lines around the hunks, too.
  code.open(review, path, side, number or 1)
end

local function open_code(review, servers)
  local row = row_here(review)
  if row.hunk == nil then return end
  local hunk = review.hunks[row.hunk]
  local side = page.side(row, vim.api.nvim_win_get_cursor(review.window)[2]) or "new"
  code.open(review, side == "old" and hunk.from or hunk.path, side, row[side] or hunk.at[2], servers)
end

local function go(review)
  local row = row_here(review)
  if row.hunk ~= nil then return open_code(review) end
  if row.to ~= nil then return show(review, row.to) end
  local ref = row.note and row.note.refs[1] or row.remark and row.remark.ref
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

-- The chat is another plugin. Without it a diff is only shown.
local function has_chat() return (pcall(require, "phenix_nvim.runtime")) end

---@return string? session
local function current_chat()
  local found, runtime = pcall(require, "phenix_nvim.runtime")
  return found and runtime.active_session and runtime.active_session() or nil
end

local function copy(text)
  vim.fn.setreg('"', text)
  say("The comments are in the unnamed register")
end

local function send_to(review, session, text)
  local change, notes = review.change, review.record.notes
  close(review)
  require("phenix_nvim.actions").load_session(session, function()
    record.write(change, { notes = {}, viewed = review.record.viewed, sent = change.commit,
      guide = review.record.guide, review = review.record.review })
    decided()
    require("phenix_nvim.runtime").prompt(session, { { kind = "text", text = text } }, function(_, problem)
      if problem == nil then return end
      -- They may not have reached the agent. New ones may exist by now.
      local kept = record.read(change)
      record.write(change, { notes = vim.list_extend(vim.deepcopy(notes), kept.notes), viewed = kept.viewed,
        guide = kept.guide, review = kept.review })
      decided()
      warn("The turn failed, so your comments are still in the review")
    end)
  end)
end

---Find out whether the current chat may get something of this review.
---@param yes string what the chat would do
---@param no string what happens else
---@param done fun(session?: string) not called if the user leaves the question
local function with_chat(review, yes, no, done)
  local ai, session = review.change.ai, current_chat()
  if not ai or session == nil then return done(nil) end
  if ai ~= "ask" then return done(session) end
  vim.ui.select({ yes, no }, { prompt = "Use the current chat for this diff?" }, function(_, choice)
    if choice ~= nil and reviews[review.tab] == review then done(choice == 1 and session or nil) end
  end)
end

local function send(review)
  local change, notes = review.change, review.record.notes
  if #notes == 0 then return warn("Write a comment with c first") end
  if change.reply ~= nil then
    return send_to(review, change.reply.session, comment.message(change.reply.intro, notes))
  end
  local text = comment.message(("About %s:"):format(change.title or "branch " .. change.branch), notes,
    change.kind == "uncommitted" or change.kind == "patch")
  with_chat(review, "Send your comments to the current chat", "Copy them", function(session)
    if session then send_to(review, session, text) else copy(text) end
  end)
end

---Ask before something that a slip must not start. The cursor starts on "Cancel".
---@param facts string[] what the user should know first
local function confirm(review, question, facts, yes, done)
  local commit = review.change.commit
  vim.ui.select({ "Cancel", yes }, {
    prompt = table.concat(vim.list_extend(vim.deepcopy(facts), { question }), " "),
    phenix = #facts > 0 and { title = question, text = table.concat(facts, "\n") } or nil,
  }, function(choice)
    -- What was asked about can change while the question is open.
    if choice == yes and reviews[review.tab] == review and review.change.commit == commit then done() end
  end)
end

local function approve(review)
  local change = review.change
  if change.kind ~= nil then return warn("Only a branch can be merged from here") end
  if change.running then return warn("Somebody still works on this change") end
  if review.newer then return warn("It changed since. Load that with R first") end
  local doubts = {}
  local unseen = 0
  for _, key in ipairs(review.keys) do unseen = unseen + (review.record.viewed[key] and 0 or 1) end
  if unseen > 0 then doubts[#doubts + 1] = ("You have not marked %d of %d hunks as seen."):format(unseen, #review.keys) end
  for _, check in ipairs(change.checks) do
    if not check.passed then doubts[#doubts + 1] = ("Check %s failed."):format(check.name) end
  end
  if #review.record.notes > 0 then doubts[#doubts + 1] = "You have comments that you did not send." end
  confirm(review, ("Merge %s into your checkout?"):format(change.commit:sub(1, 12)), doubts, "Merge", function()
    local merged, problem = git.merge(change.project, change.commit)
    if not merged then return warn(problem) end
    record.forget(change)
    close(review)
    vim.cmd.checktime()
    decided()
    say("Merged " .. change.name)
  end)
end

local function discard(review)
  local change = review.change
  if change.kind ~= nil then return warn("Only the branch of an agent can be deleted from here") end
  if change.reply == nil then return warn("This branch is not from an agent, so it is yours to delete") end
  if change.running then return warn("Somebody still works on this change") end
  confirm(review, ("Delete branch %s?"):format(change.branch), { "It has the work of " .. change.name .. "." }, "Delete",
    function()
      local removed, problem = git.discard(change.project, change.branch, change.commit)
      if not removed then return warn(problem) end
      record.forget(change)
      close(review)
      decided()
      say(("Deleted. For now `git branch NAME %s` still brings it back"):format(change.commit:sub(1, 12)))
    end)
end

---@class phenix.review.Task what an agent can do with a diff for the user
---@field key "guide"|"review" where the record has the result
---@field published string where the agent has it
---@field start string
---@field state string after the name of the model
---@field failed string
---@field silent string
---@field prompt fun(change: phenix.review.Change, hunks: phenix.review.Hunk[], left_out: string[]): string, string[]?
---@field read fun(change: phenix.review.Change, hunks: phenix.review.Hunk[], published: any, left_out: string[]): table?

---@type table<string, phenix.review.Task>
local TASKS = {
  explain = { key = "guide", published = "explained", prompt = explain_diff.prompt, read = explain_diff.guide,
    start = "Starting an agent that explains this …", state = " explains this …", failed = "No explanation: ",
    silent = "The agent did not explain the diff. Its session has the answer" },
  review = { key = "review", published = "reviewed", prompt = remarks.prompt, read = remarks.read,
    start = "Starting an agent that reviews this …", state = " reviews this …", failed = "No review: ",
    silent = "The agent did not review the diff. Its session has the answer" },
}

-- What agents were asked to do, by diff and task. The page may be closed before the
-- answer is there.
---@type table<string, { task: phenix.review.Task, change: phenix.review.Change, hunks: phenix.review.Hunk[],
---session?: string, by?: string, left_out: string[], shortened?: string[], state?: string }>
local pending = {}

local function name_of(change, kind) return message.id(change) .. " " .. kind end

-- What agents do for this diff now, for the user.
local function states(change)
  local found = {}
  for _, kind in ipairs({ "explain", "review" }) do
    local wanted = pending[name_of(change, kind)]
    if wanted ~= nil then found[#found + 1] = wanted.state end
  end
  return #found > 0 and table.concat(found, " · ") or nil
end

-- Show what agents do now wherever the diff is open.
local function show_states(change)
  for _, open in pairs(reviews) do
    if message.id(open.change) == message.id(change) then
      open.asked = states(change)
      render(open)
    end
  end
end

---@return boolean whether an answer arrived
local function take_answer(name)
  local wanted = pending[name]
  local agent = wanted and wanted.session and require("phenix_nvim.runtime").agent(wanted.session)
  local result = agent and wanted.task.read(wanted.change, wanted.hunks,
    (agent.published or {})[wanted.task.published], wanted.left_out)
  if result == nil then return false end
  local function some_of(list) return list ~= nil and #list > 0 and list or nil end
  result.left_out, result.shortened = some_of(wanted.left_out), some_of(wanted.shortened)
  result.by = wanted.by
  pending[name] = nil
  local key = wanted.task.key
  for _, review in pairs(reviews) do
    local change = review.change
    if change.branch == wanted.change.branch and change.project == wanted.change.project then
      review.asked = states(change)
      review.record[key] = result
      save(review)
      -- Who only waited for an explanation begins with what it explains first.
      local row = row_here(review)
      local waited = key == "guide" and row.head and row.hunk == review.order[1] and next(review.record.viewed) == nil
      if load(review, change) == nil then
        render(review)
        if waited then show_first(review) end
      end
      return true
    end
  end
  local kept = record.read(wanted.change)
  kept[key] = result
  record.write(wanted.change, kept)
  return true
end

-- Only some, because a question has little room.
local function some(paths)
  local text = table.concat(vim.list_slice(paths, 1, 3), ", ")
  return #paths > 3 and ("%s and %d more"):format(text, #paths - 3) or text
end

---Let a session of its own explain or review the diff. The open chats stay as they
---are, and what is there stays until the new result is complete.
---@param kind "explain"|"review"
---@param options { model?: string, ask?: boolean } see `start_background` of the chat
---@param left_out string[] files that the agent does not get
local function start_task(review, kind, options, left_out)
  local runtime = require("phenix_nvim.runtime")
  local task, change, hunks, name = TASKS[kind], review.change, review.uncut, name_of(review.change, kind)
  if pending[name] ~= nil then return say(pending[name].state) end
  local wanted = { task = task, change = change, hunks = hunks, left_out = left_out, state = task.start }
  pending[name] = wanted
  show_states(change)
  local function stop(text)
    pending[name] = nil
    show_states(change)
    if text ~= nil then warn(text) end
  end
  runtime.start_background(vim.tbl_extend("force", options, { withheld = left_out }), function(session, problem, label)
    if session == nil then
      return stop(problem and problem.kind ~= "cancelled" and (problem.message or "No agent could start") or nil)
    end
    wanted.session, wanted.by = session, label or "an agent"
    wanted.state = (label or "An agent") .. task.state
    show_states(change)
    local text
    text, wanted.shortened = task.prompt(change, hunks, left_out)
    runtime.prompt(session, { { kind = "text", text = text } }, function(_, failure)
      if pending[name] == wanted and not take_answer(name) then
        -- The chat adds where the prompt is, but nobody wrote this one.
        stop(failure and task.failed .. (failure.message or "the agent failed"):gsub(" Your prompt is still.*", "")
          or task.silent)
      end
      runtime.end_background(session)
    end)
  end)
end

---The user pressed the key, so only files that Git does not know need a question.
---@param kind "explain"|"review"
local function ask_for(review, kind)
  if not review.chat then return warn("Only the Phenix chat plugin can " .. kind .. " a diff") end
  local running = pending[name_of(review.change, kind)]
  if running ~= nil then return say(running.state) end
  local untracked, options = review.change.untracked or {}, { ask = true }
  if #untracked == 0 then return start_task(review, kind, options, {}) end
  vim.ui.select({ "Leave them out", "Share them, too" }, { prompt = "Not in Git: " .. some(untracked) },
    function(_, choice)
      if choice ~= nil and reviews[review.tab] == review then
        start_task(review, kind, options, choice == 1 and untracked or {})
      end
    end)
end

-- What a review starts with if nobody said whether an agent may help.
local function offer_explanation(review)
  local untracked = review.change.untracked or {}
  local answers = { { "Yes", {} }, { "No" } }
  if #untracked > 0 then
    answers = { { "Yes, without what is not in Git", untracked }, { "Yes, with everything", {} }, { "No" } }
  end
  vim.ui.select(answers, {
    prompt = "Explain it with an agent?" .. (#untracked > 0 and " Not in Git: " .. some(untracked) or ""),
    format_item = function(answer) return answer[1] end,
  }, function(answer)
    if answer == nil or reviews[review.tab] ~= review then return end
    if answer[2] ~= nil then return start_task(review, "explain", {}, answer[2]) end
    review.record.declined = review.change.commit
    save(review)
  end)
end

local function help()
  local buffer = vim.api.nvim_create_buf(false, true)
  vim.bo[buffer].bufhidden = "wipe"
  vim.api.nvim_buf_set_lines(buffer, 0, -1, false, HELP)
  local width = 0
  for _, line in ipairs(HELP) do width = math.max(width, #line) end
  -- The border is the user's 'winborder'; a title needs one.
  local bordered = vim.o.winborder ~= "" and vim.o.winborder ~= "none"
  local win = vim.api.nvim_open_win(buffer, true, { relative = "editor", style = "minimal",
    title = bordered and " Review " or nil, title_pos = bordered and "center" or nil, width = width, height = #HELP, row = math.max(0, math.floor((vim.o.lines - #HELP - 3) / 2)),
    col = math.max(0, math.floor((vim.o.columns - width - 2) / 2)) })
  vim.wo[win][0].winfixbuf = true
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
  map("s", toggle_sides, "side by side or below each other")
  map("S", send, "send the comments to the agent")
  map("A", approve, "approve and merge")
  map("X", discard, "discard the branch")
  map("<leader>pe", function() ask_for(review, "explain") end, "explain with a model")
  map("<leader>pr", function() ask_for(review, "review") end, "review with a model")
  map("R", M.reload, "load what the agent did since")
  map("q", close, "close")
  map("g?", help, "help")
end

-- The tab -------------------------------------------------------------------

---Read everything about the change from Git and arrange it.
---@return string? problem
function load(review, change)
  local hunks, problem = change.hunks, nil
  if hunks == nil then hunks, problem = git.hunks(change.project, change.base, change.commit) end
  if hunks == nil then return problem end
  local explained
  local kept = record.read(change)
  local found = kept.guide
  if found ~= nil and not guide.current(found, change) then
    -- Without that commit nothing counts as explained.
    explained = git.hunks(change.project, found.base or change.base, found.commit) or {}
  end
  review.loaded = review.hunks or {}
  review.uncut = hunks
  hunks, explained, review.whole = guide.cut(hunks, found and found.cuts or {}, explained)
  review.change, review.hunks, review.guide, review.newer = change, hunks, found, nil
  review.asked = states(change)
  review.record = kept
  review.segments, review.rest = guide.arrange(hunks, found and found.segments or {}, explained)
  review.keys = vim.tbl_map(key_of, hunks)
  -- Whoever has seen a hunk has seen its parts.
  for index, whole in ipairs(review.whole) do
    if kept.viewed[key_of(review.uncut[whole])] then kept.viewed[review.keys[index]] = true end
  end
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
  paint.start(review, function() vim.api.nvim__redraw({ buf = review.buffer, valid = false }) end)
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

function show_first(review)
  for _, index in ipairs(review.order) do
    if not review.record.viewed[review.keys[index]] then
      -- The first hunk has the summary of the whole change above it.
      if index ~= review.order[1] then return show(review, index) end
      return put_cursor(review, line_of(review, "hunk:" .. index))
    end
  end
end

function M.reload(review)
  if review.editor ~= nil and vim.api.nvim_win_is_valid(review.editor.win) then
    return warn("Finish your comment first. Its lines are of this commit")
  end
  if review.view ~= nil then code.close(review.view) end
  local change, problem = review.newer, nil
  if change == nil and review.change.again ~= nil then
    change, problem = review.change.again()
    if change == nil then return warn(problem) end
    change.again, change.ai = review.change.again, review.change.ai
  end
  problem = load(review, change or review.change)
  if problem ~= nil then return warn(problem) end
  render(review)
  show_first(review)
  start_paint(review)
end

---Take over what agents tell. Shown code changes only when the user asks.
function M.refresh()
  for name in pairs(pending) do take_answer(name) end
  if next(reviews) == nil then return end
  for _, change in ipairs(changes.all()) do
    for _, review in pairs(reviews) do
      local own = review.change
      if own.branch == change.branch and own.project == change.project and not vim.deep_equal(own, change) then
        if own.commit ~= change.commit or own.base ~= change.base then
          review.newer = change
          own.running = change.running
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
  for name, value in pairs({ number = false, relativenumber = false, signcolumn = "no",
    statuscolumn = "%!v:lua.require'phenix.review.page'.column()", wrap = true, linebreak = false, breakindent = true,
    -- A change of spaces must be visible.
    cursorline = true, list = true, listchars = "tab:→ ,trail:·,nbsp:␣", conceallevel = 0, spell = false,
    foldenable = true, foldmethod = "manual", foldminlines = 0, foldcolumn = "0",
    foldtext = "v:lua.require'phenix.review.page'.foldtext()", winhighlight = "Folded:PhenixReviewHead",
    fillchars = "eob: ,fold: ", scrolloff = 3,
    -- A key for the next buffer must not put a file here, where the keys would edit it.
    winfixbuf = true }) do
    vim.wo[review.window][0][name] = value
  end
end

---@param change phenix.review.Change
---@return phenix.review.Review? review unless there is nothing to show
function M.open(change)
  for _, review in pairs(reviews) do
    if review.change.branch == change.branch and review.change.project == change.project then
      vim.api.nvim_set_current_tabpage(review.tab)
      if change.kind ~= nil and review.change.commit ~= change.commit then
        review.newer = change
        render(review)
      end
      return review
    end
  end
  local review = { colors = {}, closed = {}, chat = has_chat() }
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
  return review
end

---@class phenix.review.Options
---@field ai? boolean|string whether an agent explains the diff. `true` takes the model that
---a new chat would, a string such as "ChatGPT/gpt6.3-sol" exactly that one. By default the
---user decides, unless the diff is about code that is not in the current directory.

local function open_with(change, problem, options)
  if change == nil then return warn(problem) end
  local ai = (options or {}).ai
  -- Whether the current chat may get comments.
  if change.session == nil then
    change.ai = has_chat() and (ai == nil and change.context or ai ~= nil and ai ~= false)
  end
  local review = M.open(change)
  if review == nil or not review.chat or ai == false or ai == nil and not change.context then return end
  if change.running or pending[name_of(review.change, "explain")] or review.guide ~= nil and guide.current(review.guide, review.change) then return end
  if ai ~= nil then
    start_task(review, "explain", { model = type(ai) == "string" and ai or nil }, review.change.untracked or {})
  elseif review.record.declined ~= review.change.commit then
    -- The page comes first, so that the user knows what the question is about.
    vim.schedule(function() if reviews[review.tab] == review then offer_explanation(review) end end)
  end
end

---Review the change of an agent.
---@param change phenix.review.Change
function M.judge(change) open_with(change) end

---Review any diff.
---@param diffs string|string[] the text of a patch, or a name like for |:PhenixReview|;
---several patches become one review
---@param options? phenix.review.Options
function M.review(diffs, options)
  local change, problem = sources.any(type(diffs) == "table" and diffs or { diffs })
  open_with(change, problem, options)
end

---@param name? string a branch, two commits with dots between, `--uncommitted` or a
---patch file; else the user chooses among the changes of the agents
---@param lines? integer[] first and last line of the current buffer that are a patch
function M.start(name, lines)
  if lines ~= nil then return open_with(sources.buffer(lines[1], lines[2])) end
  if name ~= nil then
    for _, change in ipairs(changes.all()) do
      if change.branch == name then return M.judge(change) end
    end
    return M.review(name)
  end
  changes.update(true, function()
    local waiting = changes.waiting()
    if #waiting == 0 then return say("No change of an agent waits for you. :help :PhenixReview has other diffs") end
    if #waiting == 1 then return M.judge(waiting[1]) end
    vim.ui.select(waiting, { prompt = "Review", format_item = function(change)
      return table.concat({ change.name, changes.OUTCOMES[change.outcome] }, " · ")
    end }, function(change) if change ~= nil then M.judge(change) end end)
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
