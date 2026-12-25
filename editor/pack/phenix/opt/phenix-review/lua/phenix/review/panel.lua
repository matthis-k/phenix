-- The text beside the code: what the change is for, its hunks in the order of
-- the explanation, and what others and the user say about it.
local changes = require("phenix.review.changes")
local record = require("phenix.review.record")

local M = {}

---@class phenix.review.Target what a line of the panel stands for
---@field hunk? integer
---@field finding? table
---@field note? phenix.review.Note
---@field about? string subject of a note that is not about code

-- The end of a path tells more than its beginning.
local function shorten(text, width)
  local length = vim.fn.strchars(text)
  if length <= width then return text end
  return width > 1 and "…" .. vim.fn.strcharpart(text, length - width + 1) or ""
end

---@param review phenix.review.Review
---@param width integer
---@return string[] lines, table[] marks, table<integer, phenix.review.Target> targets
function M.compose(review, width)
  local lines, marks, targets = {}, {}, {}
  local function add(chunks, target)
    local text = ""
    for _, chunk in ipairs(chunks) do
      local part = chunk[1]:gsub("%c", " ")
      marks[#marks + 1] = { #lines, #text, #text + #part, chunk[2] or "PhenixReviewText" }
      text = text .. part
    end
    lines[#lines + 1] = text
    targets[#lines] = target
  end
  local function paragraph(indent, text, group, target)
    for _, line in ipairs(vim.split(vim.trim(text), "\n")) do add({ { indent .. line, group } }, target) end
  end
  local change = review.change

  local function hunk_line(index)
    local hunk = review.hunks[index]
    local seen = review.record.viewed[review.keys[index]]
    local chunks = {
      { seen and "   ✓ " or "   · ", seen and "PhenixReviewSeen" or "PhenixReviewDim" },
      { vim.fs.basename(hunk.path) .. ":" .. math.max(1, hunk.at[2]), seen and "PhenixReviewDim" or nil },
    }
    if hunk.added > 0 then chunks[#chunks + 1] = { " +" .. hunk.added, "Added" } end
    if hunk.removed > 0 then chunks[#chunks + 1] = { " -" .. hunk.removed, "Removed" } end
    if hunk.about ~= nil then chunks[#chunks + 1] = { " " .. hunk.about, "PhenixReviewRest" } end
    local directory = vim.fs.dirname(hunk.path)
    if directory ~= "." then
      local used = 0
      for _, chunk in ipairs(chunks) do used = used + vim.fn.strdisplaywidth(chunk[1]) end
      chunks[#chunks + 1] = { "  " .. shorten(directory, width - used - 3), "PhenixReviewDim" }
    end
    add(chunks, { hunk = index })
  end
  local function segment(title, group, text, hunks)
    add({})
    add({ { title, group } }, { about = title })
    if text ~= nil then paragraph("   ", text, "PhenixReviewText", { about = title }) end
    for _, index in ipairs(hunks) do hunk_line(index) end
  end

  local added, removed, paths = 0, 0, {}
  for _, hunk in ipairs(review.hunks) do
    added, removed, paths[hunk.path] = added + hunk.added, removed + hunk.removed, true
  end
  local whole = { about = "The whole change" }
  local files = vim.tbl_count(paths)
  add({ { ("%d file%s "):format(files, files == 1 and "" or "s") }, { "+" .. added .. " ", "Added" },
    { "-" .. removed, "Removed" } }, whole)
  local outcome = change.running and "Somebody still works on it" or changes.OUTCOMES[change.outcome]
  if outcome ~= nil then
    add({ { outcome:sub(1, 1):upper() .. outcome:sub(2), change.outcome == "agreed" and "DiagnosticOk" or "DiagnosticWarn" } })
  end
  for _, check in ipairs(change.checks) do
    add({ { check.passed and "✓ " or "× ", check.passed and "DiagnosticOk" or "DiagnosticError" },
      { check.name .. (check.passed and " passed" or " failed") } })
  end
  if review.newer then
    add({ { "The agent changed more since. R loads it.", "DiagnosticWarn" } })
  end
  if review.guide ~= nil then
    if review.guide.overview ~= "" then
      add({})
      paragraph("", review.guide.overview, "PhenixReviewText", whole)
    end
    if review.guide.commit ~= change.commit then
      add({ { "Explained at " .. review.guide.commit:sub(1, 8) .. ". What changed since is not explained.",
        "PhenixReviewRest" } })
    end
  elseif change.session ~= nil then
    add({})
    add({ { review.asked and "The agent was asked for an explanation." or "E asks the agent for an explanation.",
      "PhenixReviewDim" } })
  end

  for index, item in ipairs(review.segments) do
    segment(index .. "  " .. item.title, "PhenixReviewTitle", item.text, item.hunks)
  end
  if review.guide ~= nil and #review.rest == 0 then
    add({})
    add({ { "Every hunk is explained", "PhenixReviewDim" } })
  else
    segment(review.guide and "Not explained" or "Changes", review.guide and "PhenixReviewRest" or "PhenixReviewTitle",
      nil, review.rest)
  end

  if #change.findings > 0 then
    add({})
    add({ { "Findings", "PhenixReviewTitle" } })
    for _, finding in ipairs(change.findings) do
      local target = { finding = finding, about = finding.id .. ": " .. finding.text }
      add({ { finding.open and " ! " or " ✓ ", finding.open and "PhenixReviewFinding" or "PhenixReviewSeen" },
        { finding.id .. " by " .. finding.by .. (finding.open and "" or ", closed"), "PhenixReviewDim" } }, target)
      paragraph("   ", finding.text, finding.open and "PhenixReviewText" or "PhenixReviewDim", target)
    end
  end
  if #review.record.notes > 0 then
    add({})
    add({ { "Your notes", "PhenixReviewTitle" } })
    for _, note in ipairs(review.record.notes) do
      local old = note.commit ~= nil and note.commit ~= change.commit
      add({ { " ● ", "PhenixReviewNote" },
        { record.place(note) .. (old and " (earlier commit)" or ""), "PhenixReviewDim" } }, { note = note })
      paragraph("   ", note.text, "PhenixReviewText", { note = note })
    end
  end
  return lines, marks, targets
end

return M
