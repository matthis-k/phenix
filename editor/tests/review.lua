-- The review shows every change, whatever the explanation or a setting says.
local explain = require("phenix.review.explain")
local git = require("phenix.review.git")
local guide = require("phenix.review.guide")
local comment = require("phenix.review.comment")
local message = require("phenix.review.message")
local page = require("phenix.review.page")
local paint = require("phenix.review.paint")
local patch = require("phenix.review.patch")
local record = require("phenix.review.record")
local remarks = require("phenix.review.remarks")
local sides = require("phenix.review.sides")
local sources = require("phenix.review.sources")

local project = vim.fn.tempname()
vim.fn.mkdir(project, "p")

local function run(...)
  local output, problem = git.run(project, { "-c", "user.name=test", "-c", "user.email=test@localhost",
    "-c", "commit.gpgsign=false", "-c", "diff.orderFile=/dev/null", ... })
  return vim.trim(assert(output, problem))
end

local function write(path, text)
  local file = assert(io.open(project .. "/" .. path, "wb"))
  file:write(text)
  file:close()
end

local function commit(message)
  run("add", "--all")
  run("commit", "--quiet", "--message", message)
  return run("rev-parse", "HEAD")
end

local function hunks(from, to)
  return assert(git.hunks(project, from, to))
end

local function named(list)
  return vim.tbl_map(function(hunk)
    return ("%s -%d,%d +%d,%d"):format(hunk.path, hunk.old[1], hunk.old[2], hunk.new[1], hunk.new[2])
      .. (hunk.about and " " .. hunk.about or "")
  end, list)
end

local function equal(found, wanted)
  assert(vim.deep_equal(found, wanted), vim.inspect(found))
end

local function numbered(first, last)
  return first .. "\n" .. ("same\n"):rep(20) .. last .. "\n"
end

run("init", "--quiet", "--initial-branch=main")
write("a b", numbered("one", "two"))
write("spaces", "x\n")
write("script", "echo\n")
write("end", "last\n")
write("ünï", "diff --git a/x b/x\n")
local base = commit("base")

-- Settings that would hide or rename something.
run("config", "diff.noprefix", "true")
run("config", "diff.external", "true")
run("config", "diff.context", "0")
run("config", "diff.orderFile", "nowhere")
write(".gitattributes", "spaces -diff\n")
write("a b", numbered("ONE", "TWO"))
write("spaces", "x \n")
write("end", "last")
write("empty", "")
write("binary", "\0\1")
write("ünï", "@@ -1 +1 @@\n")
assert(vim.uv.fs_chmod(project .. "/script", 493))
run("switch", "--quiet", "--create", "work")
local first = commit("first")

local all = hunks(base, first)
equal(named(all), {
  ".gitattributes -0,0 +1,1 new file",
  "a b -1,4 +1,4",
  "a b -19,4 +19,4",
  "binary -0,0 +0,0 new file, binary file",
  "empty -0,0 +0,0 new file",
  "end -1,1 +1,1 no newline at the end",
  "script -0,0 +0,0 mode 100644 to 100755",
  -- Its attribute hides the lines from Git, not from the two sides.
  "spaces -0,0 +0,0 binary file",
  "ünï -1,1 +1,1",
})
assert(all[3].at[1] == 22 and all[3].at[2] == 22, vim.inspect(all[3]))
assert(all[2].added == 1 and all[2].removed == 1)
equal(git.lines(project, first, "spaces"), { "x " })
equal(git.lines(project, base, "spaces"), { "x" })
equal(git.lines(project, base, "empty"), {})
assert(git.lines(project, first, "binary")[1]:find("^Binary file, 2 bytes"))

-- What no segment names, or names wrongly, is in the rest.
local function place(hunk) return { path = hunk.path, old = hunk.old, new = hunk.new } end
local segments = { { title = "Both", text = "", hunks = { place(all[3]), place(all[2]),
  { path = "a b", old = { 1, 4 }, new = { 1, 5 } } } } }
local arranged, rest = guide.arrange(all, segments)
equal(arranged[1].hunks, { 3, 2 })
equal(rest, { 1, 4, 5, 6, 7, 8, 9 })

-- After another commit only equal hunks stay explained, wherever they are now.
write("a b", "new\n" .. numbered("ONE", "Two"))
local second = commit("second")
local later = hunks(base, second)
local again
again, rest = guide.arrange(later, { { title = "", text = "", hunks = { place(all[3]), place(all[7]) } } }, all)
equal(vim.tbl_map(function(index) return later[index].path end, again[1].hunks), { "script" })
assert(#rest == #later - 1)

-- A merge conflict changes nothing in the checkout.
run("switch", "--quiet", "main")
write("a b", numbered("mine", "two"))
local mine = commit("mine")
local merged, problem = git.merge(project, second)
assert(not merged and problem:find("conflicts with your checkout in a b", 1, true), problem)
assert(run("rev-parse", "HEAD") == mine and run("status", "--porcelain") == "")
assert(not git.discard(project, "work", first), "the branch has a later commit")
assert(git.discard(project, "work", second))
assert(git.commit(project, "refs/heads/work") == nil)

local change = { project = project, branch = "work" }
local ref = { path = "a b", side = "new", first = 1, last = 2, commit = first, code = { "```", "x" } }
local note = { id = "1", text = "a b:1-2 Why?", about = "Both", refs = { ref } }
record.write(change, { notes = { note }, viewed = {}, sent = first })
equal(record.read(change), { notes = { note }, viewed = {}, sent = first })
record.forget(change)
equal(record.read(change), { notes = {}, viewed = {} })
equal(vim.split(comment.message("Please:", { note, { text = "Split it", about = comment.WHOLE, refs = {} } }), "\n"), {
  "Please:", "", "1. On \"Both\": a b:1-2 Why?", "a b:1-2, commit " .. first:sub(1, 12) .. ":", "````", "```", "x", "````",
  "", "2. On \"The whole change\": Split it",
})

-- The page has every line of every hunk once, whatever the explanation names.
local lines = {}
for _, row in ipairs(page.compose({
  change = { commit = first, findings = {}, checks = {} }, hunks = all, order = {}, rest = { 1, 4, 5, 6, 7, 8, 9 },
  keys = vim.tbl_map(tostring, vim.fn.range(1, #all)), record = { notes = {}, viewed = {} },
  guide = { commit = first, overview = "" },
  segments = { { title = "Both", text = "", hunks = { 3, 2 } }, { title = "Again", text = "", hunks = { 2 } } },
}, 80)) do
  if row.sign ~= nil then lines[#lines + 1] = row.sign .. row.text end
end
local wanted = {}
for _, index in ipairs({ 3, 2, 1, 4, 5, 6, 7, 8, 9 }) do
  local body = all[index].text:match("\n@@ [^\n]*\n(.*)") or all[index].text:match("^@@ [^\n]*\n(.*)") or ""
  for line in body:gmatch("([^\n]*)\n") do
    if line:sub(1, 1) ~= "\\" then wanted[#wanted + 1] = line end
  end
end
equal(lines, wanted)

-- Side by side, too, whatever is long, wide or invisible in a line.
run("switch", "--quiet", "--create", "sides")
write("code", table.concat({ "a = 1", "call(old)", ("long "):rep(40), "\ttab\tand  ", "same", "gone", "", "end" }, "\n") .. "\n")
local before = commit("before")
write("code", table.concat({ "first", "a = 2", "call(new)", ("lang "):rep(40) .. "  ", "\t\ttäb→\r", ("宽"):rep(90), "same",
  " ", "x", "end" }, "\n") .. "\n")
local both = hunks(before, commit("after"))
local function composed(width, stacked)
  return page.compose({ stacked = stacked, change = { commit = first, findings = {}, checks = {} }, hunks = both, order = {},
    rest = { 1 }, keys = { "1" }, record = { notes = {}, viewed = {} }, segments = {} }, width)
end
local wide, fits = composed(150)
assert(fits and not select(2, composed(100)))
local shown = { old = {}, new = {} }
for _, row in ipairs(wide) do
  if row.cells ~= nil then
    assert(vim.fn.strdisplaywidth(row.text) <= 150 - 8 - 2, "a line does not fit")
    for side, cell in pairs(row.cells) do
      assert(cell.from == #(shown[side][cell.number] or ""), "a part is missing")
      shown[side][cell.number] = (shown[side][cell.number] or "") .. cell.source:sub(cell.from + 1, cell.to)
      -- What the page shows of the part is in its place, without spaces at the end.
      if cell.to > cell.from then
        local from, to = sides.place(cell, cell.from, cell.to)
        assert(vim.trim(row.text:sub(from + 1, to)) == vim.trim(cell.text), row.text)
      end
    end
  end
end
equal(shown.old, git.lines(project, before, "code"))
equal(shown.new, git.lines(project, "sides", "code"))
local pairs_of = {}
for _, row in ipairs(wide) do
  if row.cells and row.cells.old and row.cells.new and row.cells.old.from == 0 then
    pairs_of[row.cells.old.source] = row.cells.new.source
  end
end
assert(pairs_of["a = 1"] == "a = 2" and pairs_of["call(old)"] == "call(new)", vim.inspect(pairs_of))
for _, row in ipairs((composed(150, true))) do assert(row.cells == nil) end

-- A patch says the same as Git, whoever wrote it.
all = hunks(base, first)
for _, options in ipairs({ {}, { "--no-prefix" }, { "--src-prefix=i/", "--dst-prefix=w/" } }) do
  local text = assert(git.run(project, vim.list_extend(vim.list_extend({ "-c", "diff.noprefix=false", "diff", "--no-ext-diff",
    "--find-renames", "--histogram", "--unified=3", "-O/dev/null" }, options), { base, first })))
  local parsed, prose = patch.parse("From: me\n\nWhy it is so\n---\n 9 files\n\n" .. text .. "-- \n2.43\n")
  equal(prose, "From: me\n\nWhy it is so\n---\n 9 files\n\n-- \n2.43")
  equal(named(parsed), named(all))
  equal(vim.tbl_map(git.code, parsed), vim.tbl_map(git.code, all))
end
local plain = "--- old/x.lua\t2026-01-01\n+++ new/x.lua\t2026-01-02\n@@ -1,3 +1,3 @@\n--- a\n+++ b\n\n same\n"
equal(vim.tbl_map(function(line) return line.sign .. line.text end, git.code(patch.parse(plain)[1])), { "--- a", "+++ b", " ", " same" })
for text, wanted_problem in pairs({
  ["--- a/x\n+++ b/x\n@@ -1,3 +1,3 @@\n-a\n+b\n"] = "corrupt patch",
  ["--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\nb\n"] = "corrupt patch",
  ["@@ -1 +1 @@\n-a\n+b\n"] = "without header",
  ["diff --cc x\n@@@ -1 -1 +1 @@@\n"] = "several parents",
}) do
  local parsed, why = patch.parse(text)
  assert(parsed == nil and why:find(wanted_problem, 1, true), why)
end
local moved = patch.parse('diff --git "a/\\303\\274 1" b/two\nsimilarity index 100%\nrename from "\\303\\274 1"\nrename to two\n')
equal(named(moved), { "two -0,0 +0,0 renamed" })
assert(moved[1].from == "ü 1")

-- What Git has names and endings for, compared with Git: it must make the new files
-- out of the old ones and what the page shows, also after each hunk was cut into as
-- many parts as it has lines.
local split = require("phenix.review.split").split
local odd = { "sp ace", " first", "last ", 'q"uote', "back\\slash", "tab\there", "new\nline", "ünï", "b/x", "a/b/x", "x → y", "-", "@@ -1 +1 @@" }
vim.fn.mkdir(project .. "/b", "p")
vim.fn.mkdir(project .. "/a/b", "p")
for _, name in ipairs(odd) do write(name, "one\ntwo\n") end
local contents = {
  ["no newline"] = { "a\nb", "a\nc" }, ["newline gone"] = { "a\nb\n", "a\nb" }, ["newline new"] = { "a\nb", "a\nb\n" },
  ["more at the end"] = { "a\nb", "a\nb\nc" }, ["less at the end"] = { "a\nb\nc", "a\nb" },
  ["windows"] = { "a\r\nb\r\n", "a\r\nc\r\n" }, ["to unix"] = { "a\r\nb\r\n", "a\nb\n" }, ["one return"] = { "a\nb\n", "a\r\nb\n" },
  ["block"] = { "k\n1\n2\n3\nk\n", "k\nx\n2\ny\nz\n3\nk\nend\n" }, ["emptied"] = { "a\n", "" }, ["filled"] = { "", "a\n\n" },
  ["blank"] = { "\n\n\n", "\n \n\n\n" }, ["signs"] = { "-- a\n++ b\n", "--- a\n+++ b\n@@ -1 +1 @@\ndiff --git a/x b/x\n\\ No\n" },
  ["far"] = { numbered("one", "two"), numbered("1\n2", "3") }, ["bytes"] = { "\255\n", "\254\r\n" }, ["form"] = { "a\fb\n", "a\fc\27[0m\n" },
}
for name, sides_of in pairs(contents) do write(name, sides_of[1]) end
write("gone", "x\n")
write("gone empty", "")
write("data", "\0\1")
write("moved from", numbered("one", "two"))
write("mode", "x\n")
before = commit("odd")
for _, name in ipairs(odd) do write(name, "one\n2\nthree\n") end
for name, sides_of in pairs(contents) do write(name, sides_of[2]) end
for _, name in ipairs({ "gone", "gone empty" }) do assert(vim.uv.fs_unlink(project .. "/" .. name)) end
write("data", "\0\2")
write("fresh", "x\ny")
write("fresh empty", "")
assert(vim.uv.fs_rename(project .. "/moved from", project .. "/moved to"))
write("moved to", numbered("one", "zwei"))
assert(vim.uv.fs_chmod(project .. "/mode", 493))
local after = commit("odder")
local many = hunks(before, after)

-- The tree that Git makes of these hunks. It cannot know bytes that no diff shows.
local function made(list, project_text)
  local own = { GIT_INDEX_FILE = vim.fn.tempname() }
  local function git_with(arguments, text) return assert(git.run(project, arguments, own, text)) end
  git_with({ "read-tree", before })
  local texts = vim.tbl_map(function(hunk) return hunk.path == "data" and "" or hunk.text end, list)
  git_with({ "apply", "--cached", "--unidiff-zero", "--whitespace=nowarn", "-p1" }, project_text or table.concat(texts))
  git_with({ "update-index", "--cacheinfo", "100644," .. run("rev-parse", after .. ":data") .. ",data" })
  local tree = vim.trim(git_with({ "write-tree" }))
  vim.uv.fs_unlink(own.GIT_INDEX_FILE)
  return tree
end
local tree = run("rev-parse", after .. "^{tree}")
equal(run("diff", "--no-ext-diff", "--name-status", made(many), tree), "")
local parts = {}
for _, hunk in ipairs(many) do
  local count = #git.code(hunk)
  local pieces = split(hunk, vim.fn.range(1, count))
  local joined = {}
  for _, piece in ipairs(pieces) do
    assert(#pieces == 1 or piece.added + piece.removed > 0, "a part without a change")
    vim.list_extend(joined, git.code(piece))
    -- Git puts every hunk of an empty file at its beginning, so it cannot check these.
    if hunk.old[2] > 0 then parts[#parts + 1] = piece end
  end
  equal(joined, git.code(hunk))
  if hunk.old[2] == 0 then parts[#parts + 1] = hunk end
  -- Numbers that are no lines cut nothing.
  equal(split(hunk, { 0, -1, count, count + 1, 0.5 }), { hunk })
end
assert(#parts > #many + 10)
equal(run("diff", "--no-ext-diff", "--name-status", made(parts), tree), "")

-- A patch with all of this says the same, with any kind of names, from any system.
for _, options in ipairs({ {}, { "--no-prefix" }, { "--src-prefix=i/", "--dst-prefix=w/" }, { "--binary" }, { "--unified=0" } }) do
  local text = assert(git.run(project, vim.list_extend(vim.list_extend({ "-c", "diff.noprefix=false", "diff", "--no-ext-diff",
    "--find-renames=50%", "--histogram", "-O/dev/null", "--unified=3" }, options), { before, after })))
  local parsed = assert(patch.parse(text))
  if options[1] == "--unified=0" then
    -- Other hunks, but the same lines at the same places.
    local function changed_lines(list)
      return vim.iter(list):map(function(hunk)
        return vim.tbl_map(function(line) return { hunk.path, hunk.from or "", line } end,
          vim.tbl_filter(function(line) return line.sign ~= " " end, git.code(hunk)))
      end):flatten(1):totable()
    end
    equal(changed_lines(parsed), changed_lines(many))
  else
    equal(named(parsed), named(many))
    equal(vim.tbl_map(git.code, parsed), vim.tbl_map(git.code, many))
    for index, hunk in ipairs(parsed) do assert(hunk.from == many[index].from, hunk.path) end
  end
end
local windows = patch.parse(("--- a/x y\n+++ b/x y\n@@ -1,2 +1,2 @@\n\n-a\n+b\n"):gsub("\n", "\r\n"))
equal(named(windows), { "x y -1,2 +1,2" })
equal(vim.tbl_map(function(line) return line.sign .. line.text end, git.code(windows[1])), { " ", "-a", "+b" })
equal(named(patch.parse("diff --git a/x b/x\nold mode 100644\nnew mode 100755")), { "x -0,0 +0,0 mode 100644 to 100755" })
equal(patch.parse("Only words\n"), {})

-- An explanation can name parts of a hunk. What none of them names stays unexplained,
-- and with one wrong number the hunk stays whole.
local block
for _, hunk in ipairs(many) do block = hunk.path == "block" and hunk or block end
equal(#git.code(block), 9)
local function explained_by(...)
  local published = { diff = message.id({ base = before, commit = after }), segments = {} }
  for index, item in ipairs({ ... }) do published.segments[index] = vim.tbl_extend("force", { title = "", text = "" }, item) end
  local made_of = assert(explain.guide({ base = before, commit = after }, { block }, published, {}))
  -- The page reads it from a file later.
  made_of = vim.json.decode(vim.json.encode(made_of))
  local cut = guide.cut({ block }, made_of.cuts)
  local all_lines, segments_of, left = {}, guide.arrange(cut, made_of.segments)
  for _, piece in ipairs(cut) do vim.list_extend(all_lines, git.code(piece)) end
  equal(all_lines, git.code(block))
  local function lines_in(list)
    return table.concat(vim.tbl_map(function(index)
      return table.concat(vim.tbl_map(function(line) return line.sign .. line.text end, git.code(cut[index])), ",")
    end, list), " | ")
  end
  return vim.tbl_map(function(segment) return lines_in(segment.hunks) end, segments_of), lines_in(left)
end
local everything = table.concat(vim.tbl_map(function(line) return line.sign .. line.text end, git.code(block)), ",")
local function split_as(wanted_segments, wanted_rest, ...)
  local segments_of, left = explained_by(...)
  equal({ segments_of, left }, { wanted_segments, wanted_rest })
end
split_as({ " k,-1,+x", " 2,+y,+z, 3, k,+end" }, "", { parts = { { hunk = 1, from = 1, to = 3 } } }, { parts = { { hunk = 1, from = 4, to = 9 } } })
split_as({ " k,-1,+x" }, " 2,+y,+z |  3, k,+end", { parts = { { hunk = 1, from = 1, to = 3 }, { hunk = 1, from = 7, to = 7 } } })
-- Lines between two parts, lines in both, and whatever numbers are wrong.
split_as({ " k,-1", " 2,+y | +z", "+z |  3, k,+end" }, "+x", { parts = { { hunk = 1, from = 1, to = 2 } } },
  { parts = { { hunk = 1, from = 4, to = 6 } } }, { parts = { { hunk = 1, from = 6, to = 9 } } })
for _, wrong in ipairs({ { 4, 10 }, { 0, 3 }, { 5, 4 }, { 1.5, 3 }, { "1", 3 }, {} }) do
  split_as({ "", "" }, everything, { parts = { { hunk = 1, from = 1, to = 9 } } }, { parts = { { hunk = 1, from = wrong[1], to = wrong[2] } } })
end
split_as({ " k,-1,+x", " k,-1,+x |  2,+y,+z, 3, k,+end" }, "", { parts = { { hunk = 1, from = 1, to = 3 } } }, { hunks = { 1 } })

-- Sources only read: the files, the index and the branches stay as they are.
vim.cmd.cd(project)
local function state() return { git.run(project, { "status", "--porcelain=v2", "--branch" }), git.lines(project, ":", "code") } end
write("code", "staged\n")
run("add", "code")
write("code", "x\nnow\n")
write("fresh file", "new\n")
local held = state()
local found = assert(sources.find("--uncommitted"))
equal(named(hunks(found.base, found.commit)), { "code -1,10 +1,2", "fresh file -0,0 +1,1 new file" })
equal(git.lines(project, found.commit, "code"), { "x", "now" })
assert(sources.find("HEAD~..HEAD").base == before and sources.find("HEAD~..").commit == run("rev-parse", "HEAD"))
assert(sources.find("nothing") == nil and sources.find("no..HEAD") == nil)

local function patch_of(old, new) return ("--- a/%s\n+++ b/%s\n@@ -1,2 +1,2 @@\n x\n-%s\n+%s\n"):format("code", "code", old, new) end
found = assert(sources.patch(patch_of("now", "then")))
assert(found.context and found.hunks == nil and found.state:find("^applies"), found.state)
equal(git.lines(project, found.commit, "code"), { "x", "then" })
found = assert(sources.patch(patch_of("before", "now")))
assert(found.context and found.state:find("^already"), found.state)
equal(git.lines(project, found.base, "code"), { "x", "before" })
found = assert(sources.patch(patch_of("other", "now?")))
assert(not found.context and #found.hunks == 1 and found.state:find("^does not"), found.state)
equal(found.texts.new, { code = { "x", "now?" } })
found = assert(sources.patch("--- /dev/null\n+++ b/a new\n@@ -0,0 +1 @@\n+x\n"))
assert(found.context == "ask" and found.state:find("^applies"), "a new file fits anywhere")
equal(state(), held)
-- A chat explains hunks by number. Wrong numbers and other diffs change nothing.
local prompt = explain.prompt(found, found.hunks or hunks(found.base, found.commit), {})
assert(prompt:find(message.id(found), 1, true) and prompt:find("[1] a new, new file\n```diff\n", 1, true), prompt)
local secret = explain.prompt(found, hunks(found.base, found.commit), { "a new" })
assert(secret:find("do not share these files with you", 1, true) and secret:find("[not shared]", 1, true) and prompt:find("+x", 1, true) and not secret:find("+x", 1, true), secret)
local answer = { diff = message.id(found), segments = { { title = "One", text = "Text", hunks = { 7, 1 } } } }
local told = explain.guide(found, hunks(found.base, found.commit), answer, {})
equal(told.segments[1].hunks, { { path = "a new", old = { 0, 0 }, new = { 1, 1 } } })
-- Equal files, but another base: the diff may differ.
assert(guide.current(told, found) and not guide.current(told, { base = "other", commit = found.commit }))
assert(explain.guide(found, {}, { diff = "other", segments = {} }, {}) == nil)
assert(#explain.guide(found, hunks(found.base, found.commit), answer, { "a new" }).segments[1].hunks == 0)
local huge = { path = "x", old = { 0, 0 }, new = { 1, 1 }, text = "@@ -0,0 +1 @@\n+" .. ("ä"):rep(100000) .. "\n" }
assert(#explain.prompt(found, { huge, huge }, {}) < 100 * 1024 and explain.prompt(found, { huge, huge }, {}):find("bytes left out", 1, true))

-- Only long hunks have numbers, those that an explanation can name.
local long = patch.parse("--- a/x\n+++ b/x\n@@ -0,0 +1,21 @@\n" .. ("+same\n"):rep(21) .. "\\ No newline at end of file\n")
prompt = explain.prompt(found, long, {})
assert(prompt:find("\n@@ -0,0 +1,21 @@\n1 +same\n2 +same\n", 1, true) and prompt:find("\n21 +same\n\\ No newline", 1, true), prompt)
assert(prompt:find("first and last numbers", 1, true) and not secret:find("first and last numbers", 1, true))

-- A review names lines of any hunk by number. The page has every finding, also with
-- wrong numbers, and says so.
local asked, shortened = remarks.prompt(found, { block }, {})
assert(asked:find("\n1  k\n2 -1\n3 +x\n", 1, true) and #shortened == 0, asked)
equal(select(2, remarks.prompt(found, { huge, huge }, {})), { "x" })
local function reviewed(...)
  local list = {}
  for _, item in ipairs({ ... }) do list[#list + 1] = vim.tbl_extend("keep", item, { title = "T", text = "X", severity = "low" }) end
  return assert(remarks.read(found, { block }, vim.json.decode(vim.json.encode(
    { diff = message.id(found), overview = "", findings = list })))).remarks
end
local function placed(item)
  local remark = reviewed(item)[1]
  return (remark.ref and comment.place(remark.ref) or "-") .. (remark.lost and " lost" or "")
end
equal(git.code(block)[2].sign .. git.code(block)[3].sign, "-+")
local only_old, only_new = git.code(block)[2].old, git.code(block)[3].new
equal(placed({ hunk = 1, from = 2, to = 2 }), ("block:%d (before)"):format(only_old))
equal(placed({ hunk = 1, from = 3 }), "block:" .. only_new)
equal(placed({ hunk = 1, from = 2, to = 3 }), "block:" .. only_new)
local all_of_it = ("block:%d-%d"):format(block.new[1], block.new[1] + block.new[2] - 1)
equal(placed({ hunk = 1 }), all_of_it)
for _, wrong in ipairs({ { 0, 3 }, { 4, 10 }, { 5, 4 }, { 1.5, 3 }, { "1", 3 }, { nil, 3 } }) do
  equal(placed({ hunk = 1, from = wrong[1], to = wrong[2] }), all_of_it .. " lost")
end
equal({ placed({}), placed({ hunk = 7 }), placed({ hunk = "1" }) }, { "-", "- lost", "- lost" })
equal(#reviewed(), 0)
assert(remarks.read(found, { block }, { diff = "other", findings = {} }) == nil)
equal(reviewed({ severity = "awful" })[1].severity, "medium")
-- Its lines are still named in the comment that the user makes of it, so they are sent.
local taken = reviewed({ hunk = 1, from = 3 })[1]
equal(remarks.comment(taken), ("block:%d T\nX"):format(only_new))
equal(taken.ref.code, { "x" })

-- A renamed file shows its edits, and its old lines have the old name.
write("ünï", ("same\n"):rep(12) .. "old\n")
run("add", "--all")
before = commit("long")
run("mv", "ünï", "new name")
write("new name", ("same\n"):rep(12) .. "new\n")
local renamed = hunks(before, commit("rename"))
equal(named(renamed), { "new name -10,4 +10,4 renamed" })
assert(renamed[1].from == "ünï")
equal(patch.parse(renamed[1].text)[1].from, "ünï")
assert(comment.covers({ path = "ünï", side = "old", first = 13 }, renamed[1]))
assert(not comment.covers({ path = "new name", side = "old", first = 13 }, renamed[1]))
equal(comment.message("", { { text = "new name Why?", about = "Changes", refs = {
  { path = "new name", side = "new", commit = before, code = {} } } } }, true), '\n\n1. On "Changes": new name Why?\nnew name')

-- Several patches are one review, and what they do to a line one after the other
-- is one change.
found = assert(sources.any({ patch_of("now", "then"), patch_of("then", "later") }))
equal(git.lines(project, found.commit, "code"), { "x", "later" })
equal(named(hunks(found.base, found.commit)), { "code -1,2 +1,2" })
local more = "--- /dev/null\n+++ b/more\n@@ -0,0 +1 @@\n+x\n"
found = assert(sources.any({ patch_of("now", "then"), more }))
equal(named(hunks(found.base, found.commit)), { "code -1,2 +1,2", "more -0,0 +1,1 new file" })
assert(select(2, sources.any({ "main", more })):find("^Only patches"))
vim.cmd.cd("/")
found = assert(sources.patch(patch_of("now", "then"), "x.patch"))
assert(not found.context and #found.hunks == 1, "outside of a repository")

-- Difftastic says nothing about layout, and too much about text.
found = paint.parse(vim.json.encode({ language = "Text", chunks = { { {
  lhs = { line_number = 0, changes = { { start = 0, ["end"] = 3, content = "one" }, { start = 4, ["end"] = 7, content = "two" } } },
  rhs = { line_number = 1, changes = { { start = 0, ["end"] = 3, content = "one" }, { start = 4, ["end"] = 5, content = "2" } } },
} } } }), { old = { "one two" }, new = { "", "one 2" } })
equal(found, { old = { { { 4, 7 } } }, new = { [2] = { { 4, 5 } } }, structural = false })
-- Only a line with a counterpart gets marks: here the first added one. The next is new
-- as a whole, whatever difftastic finds in it, and the last pair is all different.
local grown = git.finish({ path = "x", old = { 1, 3 }, new = { 1, 4 },
  text = "@@ -1,3 +1,4 @@\n-say(old)\n+say(new)\n+more(new, words)\n same\n-one\n+two\n" })
equal(paint.words({ grown }, { old = { { { 4, 7 } }, [3] = { { 0, 3 } } },
  new = { { { 4, 7 } }, { { 5, 8 } }, [4] = { { 0, 3 } } } }), { old = { { { 4, 7 } } }, new = { { { 4, 7 } } } })

vim.fn.delete(project, "rf")
print("phenix-review checks passed")
