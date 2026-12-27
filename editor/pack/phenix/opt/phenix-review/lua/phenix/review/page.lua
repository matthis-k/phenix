-- The review as one page: what a part of the change is for, its diff, what the
-- user says about it, then the next part. What nobody explained comes last.
local changes = require("phenix.review.changes")
local comment = require("phenix.review.comment")
local guide = require("phenix.review.guide")
local remarks = require("phenix.review.remarks")
local git = require("phenix.review.git")
local sides = require("phenix.review.sides")

local M = {}

---@class phenix.review.Row what a line of the page stands for
---@field text string
---@field marks table[] first byte, last byte, highlight
---@field column string its number and sign, for 'statuscolumn'
---@field wrapped? string the same for the rest of a line that is wrapped
---@field id string the same after the page changed
---@field hunk? integer
---@field head? boolean the line above the code of a hunk
---@field sign? "+"|"-"|" " if it is code and has one side
---@field cells? { old?: phenix.review.Cell, new?: phenix.review.Cell } if it is code and has two sides
---@field middle? integer the byte where the right side begins
---@field old? integer line number
---@field new? integer line number
---@field about? string the part that a comment here is about
---@field note? phenix.review.Note
---@field finding? table
---@field remark? phenix.review.Remark
---@field to? integer hunk that is shown elsewhere

-- Prose in the whole width of a large screen is hard to read.
local PROSE = 96
local SEVERITY = { high = "PhenixReviewHigh", medium = "PhenixReviewMedium", low = "PhenixReviewLow" }
local DONE = { dismissed = "dismissed", taken = "in your comment" }
local SIGNS = { ["+"] = "PhenixReviewAddedSign", ["-"] = "PhenixReviewRemovedSign", [" "] = "PhenixReviewNumber" }

local function count(number, word)
  return ("%d %s%s"):format(number, word, number == 1 and "" or "s")
end

local function wrap(text, width)
  local lines = {}
  for _, paragraph in ipairs(vim.split(vim.trim(text), "\n")) do
    local line = ""
    for word in paragraph:gmatch("%S+") do
      local longer = line == "" and word or line .. " " .. word
      if line ~= "" and vim.fn.strdisplaywidth(longer) > width then
        lines[#lines + 1], line = line, word
      else
        line = longer
      end
    end
    lines[#lines + 1] = line
  end
  return lines
end

---What the user must know wherever the page is scrolled to. The first things matter
---most, because the end is cut off in a narrow window.
---@param review phenix.review.Review
---@return string 'winbar'
function M.bar(review)
  local change, parts = review.change, {}
  local function add(text, group)
    parts[#parts + 1] = ("%%#%s#%s"):format(group or "WinBar", (text:gsub("%c", " "):gsub("%%", "%%%%")))
  end
  local seen, added, removed = 0, 0, 0
  for index, hunk in ipairs(review.hunks) do
    seen = seen + (review.record.viewed[review.keys[index]] and 1 or 0)
    added, removed = added + hunk.added, removed + hunk.removed
  end
  add(" " .. change.name, "Title")
  add((" · %d/%d seen"):format(seen, #review.hunks))
  if review.newer then add(" · changed since, R loads it", "DiagnosticWarn") end
  if review.asked then
    add(" · " .. review.asked, "PhenixReviewNote")
  elseif review.guide ~= nil and not guide.current(review.guide, change) then
    add(" · explanation is older", "PhenixReviewRest")
  end
  local found = review.record.review
  if found ~= nil and not guide.current(found, change) then
    add(" · review is older", "PhenixReviewRest")
  elseif found ~= nil and remarks.left(found.remarks) > 0 then
    add(" · " .. count(remarks.left(found.remarks), "finding"), "PhenixReviewFinding")
  end
  local notes = #review.record.notes
  if notes > 0 then add(" · " .. count(notes, "comment") .. " to send", "PhenixReviewNote") end
  if change.running then
    add(" · somebody still works on it", "DiagnosticWarn")
  elseif changes.OUTCOMES[change.outcome] ~= nil then
    add(" · " .. changes.OUTCOMES[change.outcome],
      change.outcome == "agreed" and "DiagnosticOk" or "DiagnosticWarn")
  end
  for _, check in ipairs(change.checks) do
    if not check.passed then add((" · × %s failed"):format(check.name), "DiagnosticError") end
  end
  add(" · +" .. added, "Added")
  add(" -" .. removed, "Removed")
  if change.state ~= nil then add(" · " .. change.state, "PhenixReviewDim") end
  return table.concat(parts) .. "%<%#WinBar#%=g? help "
end

---Hunks never change, and aligning them again for every key takes time.
local aligned = setmetatable({}, { __mode = "k" })

---@param review phenix.review.Review
---@param width integer
---@return phenix.review.Row[] rows, boolean fits whether there is room for two sides
function M.compose(review, width)
  local change, rows = review.change, {}
  local digits = 1
  for _, hunk in ipairs(review.hunks) do
    digits = math.max(digits, #tostring(hunk.old[1] + hunk.old[2]), #tostring(hunk.new[1] + hunk.new[2]))
  end
  local fits = sides.fit(width - 2 * digits - 6, digits)
  local split = fits and not review.stacked
  local half = sides.width(width - 2 * digits - 6, digits)
  local plain = (" "):rep(2)
  local prose = math.max(20, math.min(PROSE, width - 2 * digits - 9))

  local function add(id, chunks, fields)
    local row = vim.tbl_extend("force", { text = "", marks = {}, column = plain, id = id }, fields or {})
    for _, chunk in ipairs(chunks) do
      local part = chunk[1]:gsub("%c", " ")
      row.marks[#row.marks + 1] = { #row.text, #row.text + #part, chunk[2] or "PhenixReviewText" }
      row.text = row.text .. part
    end
    rows[#rows + 1] = row
  end
  local function paragraph(id, indent, text, group, fields)
    for index, line in ipairs(wrap(text, prose - #indent)) do
      -- Spaces at the end would show as dots.
      add(id .. index, { { line == "" and "" or indent .. line, group } }, fields)
    end
  end

  -- Lines that a comment or a finding is about.
  local marked = {}
  for _, finding in ipairs(change.findings) do
    local path, line = finding.text:match("^([^\n]-):(%d+)")
    if finding.open and finding.commit == change.commit and path ~= nil then
      marked[("new:%s:%s"):format(path, line)] = "%#PhenixReviewFindingSign#!"
    end
  end
  local found = review.record.review
  local reviewed = found ~= nil and guide.current(found, change)
  for _, remark in ipairs(reviewed and found.remarks or {}) do
    local ref = remark.ref
    -- Marks on a whole hunk would tell nothing.
    if remark.done == nil and ref ~= nil and #ref.code > 0 then
      for line = ref.first, ref.last do
        marked[("%s:%s:%d"):format(ref.side, ref.path, line)] = ("%%#%sSign#!"):format(SEVERITY[remark.severity])
      end
    end
  end
  for _, note in ipairs(review.record.notes) do
    for _, ref in ipairs(note.refs) do
      if ref.commit == change.commit then
        for line = ref.first or 1, ref.last or 0 do
          marked[("%s:%s:%d"):format(ref.side, ref.path, line)] = "%#PhenixReviewNoteSign#●"
        end
      end
    end
  end

  local first_shown = {}
  local function hunk_rows(part, index)
    local hunk = review.hunks[index]
    local seen = review.record.viewed[review.keys[index]]
    local chunks = { { (hunk.from and hunk.from .. " → " or "") .. hunk.path .. ":" .. math.max(1, hunk.at[2]), seen and "PhenixReviewDim" or "PhenixReviewPath" } }
    if hunk.added > 0 then chunks[#chunks + 1] = { " +" .. hunk.added, "Added" } end
    if hunk.removed > 0 then chunks[#chunks + 1] = { " -" .. hunk.removed, "Removed" } end
    if hunk.part ~= nil then chunks[#chunks + 1] = { (" part %d of %d"):format(unpack(hunk.part)), "PhenixReviewDim" } end
    if hunk.about ~= nil then chunks[#chunks + 1] = { " " .. hunk.about, "PhenixReviewRest" } end
    if first_shown[index] ~= nil then
      chunks[#chunks + 1] = { "  shown above in " .. first_shown[index], "PhenixReviewDim" }
      add(("to:%s:%d"):format(part, index), chunks, { to = index, about = part })
      return
    end
    first_shown[index] = part
    if seen then
      table.insert(chunks, 1, { "✓ ", "PhenixReviewSeen" })
    end
    add("hunk:" .. index, chunks, { hunk = index, head = true, about = part,
      column = "%#PhenixReviewHead#" .. (" "):rep(2 * digits + 5) })
    local function mark(side, number)
      return number and marked[("%s:%s:%d"):format(side, side == "old" and hunk.from or hunk.path, number)]
    end
    -- The left edge of a line: a mark, both numbers and the sign.
    local function columns(sign, note, old, new)
      return ("%%#PhenixReviewNumber#%s%%#PhenixReviewNumber#%" .. digits .. "s %" .. digits .. "s %%#%s# %s "):format(
        note or " ", old or "", new or "", SIGNS[sign], sign),
        ("%%#PhenixReviewNumber#%s%%#%s#   "):format((" "):rep(2 * digits + 3), SIGNS[sign])
    end
    local code = git.code(hunk)
    local function stacked_rows()
      for _, line in ipairs(code) do
        local column, wrapped = columns(line.sign, mark("new", line.new) or mark("old", line.old), line.old, line.new)
        rows[#rows + 1] = {
          text = line.text, marks = {}, id = ("code:%d:%d:%d"):format(index, line.old or 0, line.new or 0),
          column = column, wrapped = wrapped,
          hunk = index, sign = line.sign, old = line.old, new = line.new, about = part,
        }
      end
    end
    local function split_rows()
      aligned[hunk] = aligned[hunk] or sides.align(code)
      for _, pair in ipairs(aligned[hunk]) do
        local left = pair.old and sides.cut(pair.old, "old", half) or {}
        local right = pair.new and sides.cut(pair.new, "new", half) or {}
        for number = 1, math.max(#left, #right) do
          local old, new = left[number], right[number]
          local first = number == 1
          local note = first and pair.old and pair.old.sign == "-" and mark("old", pair.old.old)
          local column, wrapped = columns(old and old.sign or " ", note or nil, first and pair.old and pair.old.old)
          local text = old and old.text or ""
          text = text .. (" "):rep(half - vim.fn.strdisplaywidth(text))
          local row = { marks = {}, cells = { old = old, new = new }, middle = #text,
            id = ("code:%d:%d:%d:%d"):format(index, pair.old and pair.old.old or 0, pair.new and pair.new.new or 0, number),
            column = first and column or wrapped, hunk = index, about = part,
            old = old and old.number, new = new and new.number }
          local function put(piece, group)
            row.marks[#row.marks + 1] = { #text, #text + #piece, group }
            text = text .. piece
          end
          put("│", "PhenixReviewNumber")
          local sign = first and mark("new", pair.new and pair.new.new)
          if sign then
            local group, symbol = sign:match("^%%#(.-)#(.*)$")
            put(symbol, group)
          else
            put(" ", "PhenixReviewNumber")
          end
          put(("%" .. digits .. "s"):format(first and pair.new and pair.new.new or ""), "PhenixReviewNumber")
          put((" %s "):format(first and new and new.sign or " "), SIGNS[new and new.sign or " "])
          if new ~= nil then
            new.at = #text
            text = text .. new.text
          end
          -- 'listchars' would show these spaces as if they were in the code.
          row.text = text:gsub(" +$", "")
          rows[#rows + 1] = row
        end
      end
    end
    -- Little is there to compare if a hunk almost only adds or removes.
    local less, more = math.min(hunk.added, hunk.removed), math.max(hunk.added, hunk.removed)
    if split and less > 0 and (more < 16 or less * 8 >= more) then split_rows() else stacked_rows() end
    if #code == 0 and (hunk.about or ""):find("binary", 1, true) then
      add("binary:" .. index, { { change.texts and "The patch shows no lines of it."
        or "Git shows no lines of it. <CR> opens both sides.", "PhenixReviewRest" } },
        { hunk = index, about = part })
    end
  end

  -- Comments stand below the hunk that has their first line, or at the end of the part.
  local placed = {}
  local function note_rows(note)
    placed[note] = true
    for index, line in ipairs(vim.split(note.text, "\n")) do
      add(("note:%s:%d"):format(note.id, index), { { index == 1 and "● " or "  ", "PhenixReviewNote" },
        { line, "PhenixReviewNoteText" } }, { note = note })
    end
  end
  local function remark_rows(remark, part)
    placed[remark] = true
    local group, fields = SEVERITY[remark.severity], { remark = remark, about = part }
    if remark.done ~= nil then
      return add("remark:" .. remark.id, { { "✓ " .. remark.title, "PhenixReviewDim" },
        { " · " .. DONE[remark.done], "PhenixReviewDim" } }, fields)
    end
    add("remark:" .. remark.id, { { "! " .. remark.severity .. "  ", group }, { remark.title, group } }, fields)
    paragraph("remark:" .. remark.id .. ":", "  ", remark.text, "PhenixReviewText", fields)
    if remark.lost then
      add("lost:" .. remark.id, { { "  It names lines that are not there, so it may be about others.",
        "PhenixReviewRest" } }, fields)
    end
  end
  local function remarks_of(part, index)
    for _, remark in ipairs(reviewed and found.remarks or {}) do
      if remark.ref ~= nil and not placed[remark] and first_shown[index] == part
        and comment.covers(remark.ref, review.hunks[index]) then remark_rows(remark, part) end
    end
  end
  local function notes_of(part, hunks, whole)
    for _, note in ipairs(review.record.notes) do
      local here = whole and note.about == part
      local ref = note.refs[1]
      if ref ~= nil and ref.commit == change.commit then
        here = false
        for _, index in ipairs(hunks) do
          here = here or first_shown[index] == part and comment.covers(ref, review.hunks[index])
        end
      end
      if here and not placed[note] then note_rows(note) end
    end
  end
  local function part_rows(title, name, group, text, hunks)
    add("gap:" .. name, {})
    add("part:" .. name, { { title, group } }, { about = name, part = true,
      closed = "%#PhenixReviewHead#" .. (" "):rep(2 * digits + 5) })
    if text ~= nil then paragraph("text:" .. name .. ":", "   ", text, "PhenixReviewText", { about = name }) end
    for _, index in ipairs(hunks) do
      hunk_rows(name, index)
      remarks_of(name, index)
      notes_of(name, { index }, false)
    end
    notes_of(name, hunks, true)
  end

  local added, removed, paths = 0, 0, {}
  for _, hunk in ipairs(review.hunks) do
    added, removed, paths[hunk.path] = added + hunk.added, removed + hunk.removed, true
  end
  local whole = { about = comment.WHOLE }
  local files = vim.tbl_count(paths)
  local status = { { count(files, "file") .. " " }, { "+" .. added .. " ", "Added" },
    { "-" .. removed, "Removed" } }
  local outcome = change.running and "somebody still works on it" or changes.OUTCOMES[change.outcome]
  if change.state ~= nil then status[#status + 1] = { " · " .. change.state, "PhenixReviewDim" } end
  if change.texts ~= nil and (change.ai or review.asked or review.guide or found) then
    status[#status + 1] = { " · an agent sees no more than that", "DiagnosticWarn" }
  end
  if outcome ~= nil then
    status[#status + 1] = { " · " .. outcome, change.outcome == "agreed" and "DiagnosticOk" or "DiagnosticWarn" }
  end
  for _, check in ipairs(change.checks) do
    status[#status + 1] = { " · " .. (check.passed and "✓ " or "× ") .. check.name
      .. (check.passed and " passed" or " failed"), check.passed and "DiagnosticOk" or "DiagnosticError" }
  end
  add("status", status, whole)
  -- What a patch has besides diffs, such as the message of its commit.
  if (change.text or "") ~= "" then paragraph("text:", "", change.text, "PhenixReviewText", whole) end
  if review.newer then
    add("newer", { { change.session and "The agent changed more since. R loads it."
      or "It changed since. R loads it.", "DiagnosticWarn" } })
  end
  if review.guide ~= nil then
    if review.guide.overview ~= "" then
      paragraph("overview:", "", review.guide.overview, "PhenixReviewText", whole)
    end
    if not guide.current(review.guide, change) then
      local place = review.guide.commit == change.commit and "against " .. review.guide.base:sub(1, 8)
        or "at " .. review.guide.commit:sub(1, 8)
      add("stale", { { "Explained " .. place .. ". What changed since is not explained.",
        "PhenixReviewRest" } })
    end
  end
  if review.guide ~= nil and review.guide.left_out ~= nil then
    paragraph("left-out:", "", "The agent did not get " .. table.concat(review.guide.left_out, ", ") .. ".",
      "PhenixReviewRest")
  end
  if found ~= nil then
    local place = reviewed and "" or found.commit == change.commit and " against " .. found.base:sub(1, 8)
      or " at " .. found.commit:sub(1, 8)
    add("review", { { ("Reviewed%s by %s: "):format(place, found.by), "PhenixReviewText" },
      #found.remarks > 0 and { count(#found.remarks, "finding"), "PhenixReviewFinding" }
        or { "nothing found, which does not prove that nothing is wrong", "PhenixReviewText" } }, whole)
    if found.overview ~= "" then paragraph("review:", "", found.overview, "PhenixReviewText", whole) end
    if found.left_out ~= nil then
      paragraph("review-left-out:", "", "The reviewer did not get " .. table.concat(found.left_out, ", ") .. ".",
        "PhenixReviewRest")
    end
    if found.shortened ~= nil then
      paragraph("shortened:", "", "The diff is too long for one message, so the reviewer got only the beginning of hunks in "
        .. table.concat(found.shortened, ", ") .. ".", "PhenixReviewRest")
    end
    if not reviewed then
      add("review-stale", { { "What changed since is not reviewed." .. (#found.remarks > 0
        and " Its findings are at the end." or ""), "PhenixReviewRest" } })
    end
    -- What is about the whole change has its text here, the others below their code.
    for _, remark in ipairs(reviewed and found.remarks or {}) do
      if remark.ref == nil then
        remark_rows(remark, comment.WHOLE)
      else
        local dim = remark.done ~= nil and "PhenixReviewDim"
        add("list:" .. remark.id, { { remark.done and "✓ " or "! ", dim or SEVERITY[remark.severity] },
          { remark.title .. "  ", dim or "PhenixReviewText" }, { comment.place(remark.ref), dim or "PhenixReviewPath" } },
          { remark = remark, about = comment.WHOLE })
      end
    end
  end
  if review.asked then add("ask", { { review.asked, "PhenixReviewNote" } }) end
  if review.chat and not review.asked and (review.guide == nil or found == nil) then
    local keys = {}
    if review.guide == nil then keys[#keys + 1] = "<leader>pe lets an agent explain this" end
    if found == nil then keys[#keys + 1] = "<leader>pr lets one review it" end
    add("ask", { { table.concat(keys, ", ") .. ".", "PhenixReviewDim" } })
  end
  notes_of(comment.WHOLE, {}, true)

  for index, item in ipairs(review.segments) do
    part_rows(index .. "  " .. item.title, item.title, "PhenixReviewTitle", item.text, item.hunks)
  end
  if review.guide ~= nil and #review.rest == 0 then
    add("gap:rest", {})
    add("rest", { { "Every hunk is explained", "PhenixReviewDim" } })
  else
    local name = review.guide and "Not explained" or "Changes"
    part_rows(name, name, review.guide and "PhenixReviewRest" or "PhenixReviewTitle", nil, review.rest)
  end

  if #change.findings > 0 then
    add("gap:findings", {})
    add("findings", { { "Findings", "PhenixReviewTitle" } })
    for _, finding in ipairs(change.findings) do
      paragraph("finding:" .. finding.id .. ":", "   ", ("%s %s by %s%s: %s"):format(finding.open and "!" or "✓",
        finding.id, finding.by, finding.open and "" or ", closed", finding.text),
        finding.open and "PhenixReviewFinding" or "PhenixReviewDim", { finding = finding, about = "Finding " .. finding.id })
    end
    for _, finding in ipairs(change.findings) do notes_of("Finding " .. finding.id, {}, true) end
  end
  -- Also those of a hunk that nobody can find.
  local others = vim.tbl_filter(function(remark) return not placed[remark] end, found and found.remarks or {})
  if #others > 0 then
    add("gap:others", {})
    add("others", { { reviewed and "Other findings" or "Findings of an earlier version", "PhenixReviewTitle" } })
    for _, remark in ipairs(others) do
      if remark.ref ~= nil then
        add("place:" .. remark.id, { { comment.place(remark.ref), "PhenixReviewPath" } },
          { remark = remark, about = comment.WHOLE })
      end
      remark_rows(remark, comment.WHOLE)
    end
  end
  local left = vim.tbl_filter(function(note) return not placed[note] end, review.record.notes)
  if #left > 0 then
    add("gap:earlier", {})
    add("earlier", { { "Other comments", "PhenixReviewTitle" } })
    for _, note in ipairs(left) do note_rows(note) end
  end
  return rows, fits
end

---The side that a place on the page belongs to. Lines that are the same on both
---sides count as after.
---@param row phenix.review.Row
---@param column integer byte in its text
---@return "old"|"new"|nil
function M.side(row, column)
  if row.sign ~= nil then return row.sign == "-" and "old" or "new" end
  if row.cells == nil then return nil end
  local old = row.cells.old
  if old ~= nil and old.sign == "-" and (column < row.middle or row.cells.new == nil) then return "old" end
  return row.cells.new and "new" or "old"
end

---The code of a line of the page on one side.
---@param row phenix.review.Row
---@param side "old"|"new"
function M.source(row, side)
  if row.sign ~= nil then return row.text end
  return row.cells[side].source
end

---@class phenix.review.Fold
---@field key string the same one in later versions of the page
---@field first integer
---@field last integer
---@field seen boolean
---@field part? boolean
---@field hunks integer[]

---The folds of the page, each part before its hunks.
---@param review phenix.review.Review
---@return phenix.review.Fold[]
function M.folds(review)
  local folds, part, hunk = {}, nil, nil
  for line, row in ipairs(review.rows) do
    if row.part then
      part = { key = "part:" .. row.about, first = line, last = line, part = true, hunks = {}, seen = false }
      folds[#folds + 1] = part
    elseif vim.startswith(row.id, "gap:") then
      part = nil
    end
    if part ~= nil then part.last = line end
    if row.head then
      local key = review.keys[row.hunk]
      hunk = { key = key, first = line, last = line, hunks = { row.hunk }, seen = review.record.viewed[key] == true }
      folds[#folds + 1] = hunk
      if part ~= nil then
        part.seen = hunk.seen and (part.seen or #part.hunks == 0)
        table.insert(part.hunks, row.hunk)
      end
    elseif row.hunk ~= nil then
      hunk.last = line
    end
  end
  return folds
end

---For 'foldtext'. The first line tells what is in the fold.
function M.foldtext()
  local first, last = vim.v.foldstart, vim.v.foldend
  local rows = M.rows_of[vim.api.nvim_get_current_buf()]
  local row = rows and rows[first]
  if row == nil then return vim.fn.foldtext() end
  local chunks = {}
  for _, mark in ipairs(row.marks) do chunks[#chunks + 1] = { row.text:sub(mark[1] + 1, mark[2]), mark[3] } end
  if row.part then
    local hunks, notes, findings, known = 0, 0, 0, {}
    for line = first, last do
      local inside = rows[line]
      if inside.head then hunks = hunks + 1 end
      if inside.note ~= nil and not known[inside.note] then notes, known[inside.note] = notes + 1, true end
      local remark = inside.remark
      if remark ~= nil and remark.done == nil and not known[remark] then findings, known[remark] = findings + 1, true end
    end
    chunks[#chunks + 1] = { " · " .. count(hunks, "hunk"), "PhenixReviewDim" }
    if findings > 0 then chunks[#chunks + 1] = { " · " .. count(findings, "finding"), "PhenixReviewFinding" } end
    if notes > 0 then chunks[#chunks + 1] = { " · " .. count(notes, "comment"), "PhenixReviewNote" } end
  end
  chunks[#chunks + 1] = { " …", "PhenixReviewDim" }
  return chunks
end

---For 'statuscolumn'.
function M.column()
  local rows = M.rows_of[vim.api.nvim_win_get_buf(vim.g.statusline_winid)]
  local row = rows and rows[vim.v.lnum]
  if row == nil then return "" end
  if vim.v.virtnum ~= 0 then return row.wrapped or "" end
  if row.part and vim.fn.foldclosed(vim.v.lnum) ~= -1 then return row.closed end
  -- The background of code covers 'cursorline'.
  return vim.v.relnum == 0 and row.column:gsub("PhenixReviewNumber#", "PhenixReviewNumberCurrent#") or row.column
end

---@type table<integer, phenix.review.Row[]> by buffer
M.rows_of = {}

return M
