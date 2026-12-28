-- Comments of the user. A comment names lines in its text, such as
-- `src/main.lua:3-5`, and the agent gets the code of those that are still there.
local M = {}

M.WHOLE = "The whole change"

---@class phenix.review.Ref
---@field path string
---@field side "old"|"new"
---@field first? integer without lines it is about the file
---@field last? integer
---@field commit string the change, also for the old side
---@field code string[]

---@class phenix.review.Note
---@field id string
---@field text string
---@field about string the part of the change that it stands in
---@field refs phenix.review.Ref[]

---@param ref phenix.review.Ref
function M.place(ref)
  if ref.first == nil then return ref.path end
  local lines = ref.first == ref.last and tostring(ref.first) or ref.first .. "-" .. ref.last
  return ("%s:%s%s"):format(ref.path, lines, ref.side == "old" and " (before)" or "")
end

---Whether the text still names it, and not a longer one that begins the same.
local function names(text, ref)
  local place, from = M.place(ref), 1
  while true do
    local start, stop = text:find(place, from, true)
    if start == nil then return false end
    local rest = text:sub(stop + 1)
    if ref.side == "old" and ref.first or not (rest:find("^[%-:]?%d") or vim.startswith(rest, " (before)")) then return true end
    from = stop + 1
  end
end

function M.covers(ref, hunk)
  local range = hunk[ref.side]
  if (ref.side == "old" and hunk.from or hunk.path) ~= ref.path then return false end
  return ref.first == nil or ref.first >= range[1] and ref.first < range[1] + range[2]
end

---All comments as a message to the agent.
---@param notes phenix.review.Note[]
---@param nameless? boolean what the lines are from is no commit
function M.message(intro, notes, nameless)
  local parts = { intro }
  for index, note in ipairs(notes) do
    local lines = { ("%d. On \"%s\": %s"):format(index, note.about, note.text) }
    for _, ref in ipairs(note.refs) do
      lines[#lines + 1] = nameless and M.place(ref) or ("%s, commit %s"):format(M.place(ref), ref.commit:sub(1, 12))
      if #ref.code > 0 then
        local fence = "```"
        while table.concat(ref.code, "\n"):find(fence, 1, true) do fence = fence .. "`" end
        lines[#lines] = lines[#lines] .. ":"
        lines[#lines + 1] = fence
        vim.list_extend(lines, ref.code)
        lines[#lines + 1] = fence
      end
    end
    parts[#parts + 1] = table.concat(lines, "\n")
  end
  return table.concat(parts, "\n\n")
end

local function insert(refs)
  if #refs == 0 then return end
  local before = vim.api.nvim_get_current_line():sub(1, vim.fn.col("."))
  local gap = before:find("%S$") and " " or ""
  vim.api.nvim_put({ gap .. table.concat(vim.tbl_map(M.place, refs), " ") .. " " }, "c", before ~= "", true)
end

local function type_on()
  vim.cmd.startinsert({ bang = vim.fn.col(".") >= vim.fn.col("$") - 1 })
end

---Write a comment below the code, which stays usable: `c` there adds the lines
---under the cursor to the open comment.
---@param review phenix.review.Review
---@param note phenix.review.Note
---@param refs phenix.review.Ref[] to add to its text
---@param done fun(note: phenix.review.Note) with an empty text if the user removed it
function M.write(review, note, refs, done)
  local editor = review.editor
  if editor ~= nil and vim.api.nvim_win_is_valid(editor.win) then
    vim.api.nvim_set_current_win(editor.win)
    vim.list_extend(editor.refs, refs)
    insert(refs)
    return type_on()
  end
  local buffer = vim.api.nvim_create_buf(false, true)
  vim.bo[buffer].bufhidden = "wipe"
  vim.bo[buffer].filetype = "markdown"
  vim.api.nvim_buf_set_lines(buffer, 0, -1, false, vim.split(note.text, "\n"))
  local win = vim.api.nvim_open_win(buffer, true, { split = "below", win = -1, height = 7 })
  for name, value in pairs({ number = false, relativenumber = false, signcolumn = "no", foldcolumn = "0",
    statuscolumn = "", wrap = true, linebreak = true, spell = false, conceallevel = 0, winfixheight = true,
    winbar = "%#Title# Comment %#WinBar#· <CR> or <C-s> keeps it · q drops it · c in the code adds a line or selection" }) do
    vim.wo[win][0][name] = value
  end
  editor = { win = win, refs = vim.list_extend(vim.deepcopy(note.refs), refs) }
  review.editor = editor
  local function leave()
    vim.cmd.stopinsert()
    review.editor = nil
    pcall(vim.api.nvim_win_close, win, true)
  end
  local function keep()
    local text = vim.trim(table.concat(vim.api.nvim_buf_get_lines(buffer, 0, -1, false), "\n"))
    leave()
    note.text = text
    local seen = {}
    note.refs = vim.tbl_filter(function(ref)
      local place = M.place(ref)
      local wanted = names(text, ref) and not seen[place]
      seen[place] = true
      return wanted
    end, editor.refs)
    done(note)
  end
  vim.keymap.set("n", "<CR>", keep, { buf = buffer, desc = "Review: keep the comment" })
  vim.keymap.set({ "n", "i" }, "<C-s>", keep, { buf = buffer, desc = "Review: keep the comment" })
  vim.keymap.set("n", "q", leave, { buf = buffer, desc = "Review: drop the comment" })
  vim.api.nvim_win_set_cursor(win, { vim.api.nvim_buf_line_count(buffer), 0 })
  vim.cmd("normal! $")
  insert(refs)
  type_on()
end

return M
