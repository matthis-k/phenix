-- An agent with managed sessions that answers from a script. The scenarios of
-- the chat run it with `nvim -l`, because a scenario has no sign-in. With the
-- argument `plan` its sessions belong to an account that has limits.
local plan = vim.list_contains(arg, "plan")
local META = "io.github.matthis-k.phenix-ai/"
local ANSWER = table.concat({
  "There are three ways:", "",
  "1. One process per session.",
  "2. One service for all of them. They share",
  "   the connections.",
  "3. Load on demand.", "",
  "I would take the second one.", "",
}, "\n")
local TASK = "Please do this: **%s**.\n\n- Look at `lua/parser.lua` first.\n- Report what you are not sure about."
local THANKS = "Thank you, that helps.\n\nI will tell the user:\n\n1. what you found\n2. what is still open"
local sessions, order = {}, {}

local function send(message)
  message.jsonrpc = "2.0"
  io.stdout:write(vim.json.encode(message), "\n")
  io.stdout:flush()
end

local function describe(session)
  return { parent = session.parent or vim.NIL, name = session.name or vim.NIL,
    state = session.state, blocked = session.blocked, last = session.last, asking = session.asking,
    published = session.published,
    model = "scripted", queued = 0 }
end

local function changed(session, state)
  session.state = state
  send({ method = "_phenix/session/changed",
    params = vim.tbl_extend("force", describe(session), { sessionId = session.id }) })
end

local function create(cwd, parent, name)
  local session = { id = "s-" .. (#order + 1), cwd = cwd, parent = parent, name = name,
    state = "idle", log = {} }
  sessions[session.id], order[#order + 1] = session, session
  return session
end

local function update(session, kind, content, origin)
  local value = { sessionUpdate = kind, content = content,
    _meta = origin and { [META .. "origin"] = origin } or nil }
  table.insert(session.log, value)
  if session.open then
    send({ method = "session/update", params = { sessionId = session.id, update = value } })
  end
end

local calls = 0

local function call(session, tool, input, output)
  calls = calls + 1
  local id = "call-" .. calls
  for _, value in ipairs({
    { sessionUpdate = "tool_call", toolCallId = id, title = tool .. " (local)", status = "pending",
      rawInput = input },
    { sessionUpdate = "tool_call_update", toolCallId = id, status = "completed", content = {
      { type = "content", content = { type = "text", text = output or "ok" } } } },
  }) do
    table.insert(session.log, value)
    send({ method = "session/update", params = { sessionId = session.id, update = value } })
  end
end

-- The limits belong to the account, so all sessions share them.
local refused = false

local function usage()
  return { reported = true, observed_at = os.time(), windows = {
    { label = "month", unit = "percent", limit = 100, remaining = refused and 0 or 12,
      resets_at = os.time() + 18 * 86400 },
    { label = "5h", unit = "percent", limit = 100, remaining = 95, resets_at = os.time() + 3600 },
  } }
end

local function git(...)
  local result = vim.system({ "git", "-C", "project", "-c", "user.name=agent",
    "-c", "user.email=agent@localhost", "-c", "commit.gpgsign=false", ... }):wait()
  assert(result.code == 0, result.stderr)
  return vim.trim(result.stdout)
end

local function write(path, ...)
  local file = assert(io.open("project/" .. path, "w"))
  file:write(table.concat({ ... }, "\n"), "\n")
  file:close()
end

-- A change for the user to judge, as an agent with a worktree publishes it. The
-- user's remarks lead to a second commit.
local function work(session)
  if session.published == nil then
    vim.fn.mkdir("project/src", "p")
    git("init", "--quiet", "--initial-branch=main")
    write("src/greet.lua", "local M = {}", "", "function M.greet(name)", '  print("Hello " .. name)', "end",
      "", "return M")
    write("src/main.lua", 'local greet = require("greet")', "", "greet.greet(arg[1])")
    local words = "-- " .. ("the same words "):rep(5)
    write("settings.lua", "return { color = true }", words .. "before")
    git("add", "."); git("commit", "--quiet", "-m", "start")
    local base = git("rev-parse", "HEAD")
    git("checkout", "--quiet", "-b", "phenix/greeting-1")
    write("src/greet.lua", "local M = {}", "", "---@return string", "function M.greeting(name)",
      '  if name == nil then return "Hello" end', '  return "Hello " .. name', "end", "", "return M")
    write("src/main.lua", 'local greet = require("greet")', "", "print(greet.greeting(arg[1]))")
    write("settings.lua", "return { color = false }", words .. "after")
    git("commit", "--quiet", "-am", "greet nobody")
    local commit = git("rev-parse", "HEAD")
    git("checkout", "--quiet", "main")
    git("worktree", "add", "--quiet", "--detach", "../tree", commit)
    session.published = { change = { name = "greeting", project = vim.fn.getcwd() .. "/project",
      directory = vim.fn.getcwd() .. "/tree", branch = "phenix/greeting-1", base = base, commit = commit, running = false,
      outcome = "agreed", checks = { { name = "test", passed = true } },
      findings = { { id = "F1", by = "greeting-2-glm", open = false, commit = commit,
        text = "src/greet.lua:5 fails without a name" } },
      reply = { session = session.id, intro = "I reviewed the change of review greeting. Please continue it:" }, } }
    return "The change is ready for you."
  end
  local change = session.published.change
  git("checkout", "--quiet", change.branch)
  git("checkout", "--quiet", change.base, "--", "settings.lua")
  git("commit", "--quiet", "-am", "keep the color")
  change.commit = git("rev-parse", "HEAD")
  git("checkout", "--quiet", "main")
  return "I took the color setting out of the change."
end

-- Only a part of it, and one hunk in two parts.
local function explain_greeting(diff)
  return { diff = diff,
    overview = "The greeting no longer fails without a name. The function returns the text now, and the "
      .. "program prints it.",
    segments = {
      { title = "Build the greeting", text = "Returning the text makes it testable.", hunks = {},
        parts = { { hunk = 2, from = 1, to = 6 } } },
      { title = "Greet nobody", text = "Look at the case without a name.", hunks = {},
        parts = { { hunk = 2, from = 7, to = 9 } } },
      { title = "Print it", text = "The caller of segment 1 now does the output.", hunks = { 3 } },
    } }
end

local function turn(session, prompt, answer, origin)
  session.blocked = nil
  changed(session, "running")
  local words = ""
  for _, block in ipairs(prompt) do
    update(session, "user_message_chunk", block, origin)
    words = words .. (block.text or "")
  end
  if answer == nil then
    answer = ANSWER
    if #prompt > 1 then answer = "I see " .. (#prompt - 1) .. " pictures." end
    if words:find("split", 1, true) then answer = "I started two sessions." end
  end
  local function say(text)
    for word in text:gmatch("%S*%s*") do
      if word ~= "" then
        vim.uv.sleep(5)
        update(session, "agent_message_chunk", { type = "text", text = word })
      end
    end
  end
  local diff = words:match("Call diff%-explain with the name (%x+)")
  if diff ~= nil then
    call(session, "diff-explain")
    session.published = { explained = words:find("greeting", 1, true) and explain_greeting(diff) or { diff = diff, overview = "One line changes, says " .. session.id .. ".",
      segments = { { title = "What it returns", text = "Callers get a second value.\n\nNothing else uses it.", hunks = { 1 } } } } }
    answer = "I explained it."
  elseif words:find("greeting", 1, true) then
    answer = work(session)
  elseif words:find("Fix", 1, true) then
    say("I read the test first.\n\n")
    call(session, "workspace-read", "tests/parser.lua", 'local parser = require("parser")\nassert(parser.sum("1 + 2 * 3") == 7)\n')
    say("\n\nNow I edit the parser.\n\n")
    call(session, "workspace-edit", { path = "lua/parser.lua",
      old = "function M.sum(text)\n  return add(text)\nend\n",
      new = "function M.sum(text)\n  -- Products first.\n  return add(multiply(text))\nend\n" }, "edited")
    call(session, "run-command", "tests", "exit: exit status: 1\nstdout:\nparser *sum* ok\nparser *product* ok\n"
      .. "\nstderr:\nlint: 1 warning\n")
    answer = "\n\nThe test passes."
  end
  local names = {}
  if session.parent == nil and words:find("split", 1, true) then
    names = { "review-parser", "write-tests" }
  end
  for _, name in ipairs(names) do
    call(session, "agent-start", { name = name, task = TASK:format(name) }, '{"started":"' .. name .. '"}')
  end
  say(answer)
  session.last = "complete"
  changed(session, "idle")
  local parent = { kind = "agent", session = session.id, name = "orchestrator" }
  for _, name in ipairs(names) do
    local worker = create(session.cwd, session.id, name)
    turn(worker, { { type = "text", text = TASK:format(name) } }, "Done: " .. name .. ".", parent)
    -- The report starts a turn, in which the orchestrator writes back once.
    changed(session, "running")
    update(session, "user_message_chunk", { type = "text",
      text = "Report from agent " .. name .. ":\n\nDone: " .. name .. "." },
      { kind = "agent", session = worker.id, name = name })
    call(session, "agent-message", { name = name, text = THANKS }, "sent")
    say("I thanked " .. name .. ".")
    changed(session, "idle")
  end
end

-- Prompts whose tool waits for the user, by the ID of the question.
local questions = {}

-- Prompts with these words end in a state that needs the user.
local function needs_user(session, prompt, id)
  local words = prompt[1].text or ""
  if words:find("do not share", 1, true) then
    questions["q-" .. id] = function(answer)
      assert(answer.outcome.optionId == "deny")
      turn(session, prompt)
      send({ id = id, result = { stopReason = "end_turn" } })
    end
    send({ id = "q-" .. id, method = "session/request_permission", params = { sessionId = session.id,
      toolCall = { toolCallId = "read", title = 'Share with scripted · project / workspace-read · "./secret.txt"' },
      options = { { optionId = "deny", name = "Deny", kind = "reject_once" },
        { optionId = "allow", name = "Allow once", kind = "allow_once" } } } })
    return true
  elseif words:find("Deploy", 1, true) then
    session.asking = true
    changed(session, "running")
    update(session, "user_message_chunk", prompt[1])
    questions["q-" .. id] = function()
      session.asking = false
      turn(session, {}, "Deployed.")
      send({ id = id, result = { stopReason = "end_turn" } })
    end
    send({ id = "q-" .. id, method = "session/request_permission", params = { sessionId = session.id,
      toolCall = { toolCallId = "deploy", title = "deploy (production)" },
      options = { { optionId = "allow", name = "Allow once", kind = "allow_once" },
        { optionId = "deny", name = "Deny", kind = "reject_once" } } } })
    return true
  elseif words:find("everything", 1, true) then
    session.blocked, session.last = "sign-in", "failed"
    changed(session, "running")
    update(session, "user_message_chunk", prompt[1])
    changed(session, "blocked")
    send({ id = id, error = { code = -32603, message = "Internal error", data = {
      format = "phenix.basic.error.v1", code = "ModelFailed", message = "Sign in again." } } })
    return true
  end
  return false
end

local methods = {
  initialize = function()
    local meta = { [META .. "managedSessions"] = true }
    if plan then
      meta[META .. "modelSelection"], meta[META .. "modelSwitch"] = true, true
      meta[META .. "usageReports"] = true
      meta[META .. "anonymousModels"] = { { anonymous = true, provider_id = "opencode-go",
        connection_id = "go", protocol_id = "openai", model_id = "glm-5.3-flash" } }
    end
    return { protocolVersion = 1, agentCapabilities = { loadSession = true,
      sessionCapabilities = { list = vim.empty_dict() }, promptCapabilities = { image = true },
      _meta = meta } }
  end,
  ["_phenix/credentials/capabilities"] = function() return { profiles = {} } end,
  ["_phenix/providers/list"] = function()
    return { revision = 1, providers = { { id = "opencode-go",
      connections = { { id = "go", label = "OpenCode Go" } } } } }
  end,
  ["_phenix/providers/usage"] = usage,
  ["session/new"] = function(params)
    local session = create(params.cwd)
    session.open = true
    return { sessionId = session.id }
  end,
  ["session/list"] = function()
    return { sessions = vim.tbl_map(function(session)
      return { sessionId = session.id, cwd = session.cwd, title = session.id,
        _meta = { [META .. "agent"] = describe(session) } }
    end, order) }
  end,
  ["session/load"] = function(params)
    local session = sessions[params.sessionId]
    for _, value in ipairs(session.log) do
      send({ method = "session/update", params = { sessionId = session.id, update = value,
        _meta = { [META .. "replay"] = true } } })
    end
    session.open = true
    return vim.empty_dict()
  end,
  ["session/prompt"] = function(params)
    if plan and vim.json.encode(params.prompt):find("the whole repository", 1, true) then
      refused = true
      return nil, { code = -32603, message = "Internal error", data = { usage_limit = true,
        format = "phenix.basic.error.v1", code = "ModelFailed", message = "The monthly limit is reached." } }
    end
    turn(sessions[params.sessionId], params.prompt)
    return { stopReason = "end_turn", _meta = { [META .. "turn"] = { toolCalls = 2, failedTools = 0,
      lastInputTokens = 12345, lastOutputTokens = 678 } } }
  end,
}

for line in io.lines() do
  local message = vim.json.decode(line)
  local method = methods[message.method]
  if questions[message.id] ~= nil then
    questions[message.id](message.result)
    questions[message.id] = nil
  elseif message.method == "session/prompt"
    and needs_user(sessions[message.params.sessionId], message.params.prompt, message.id) then
    -- It answers itself, now or after the user.
  elseif message.id ~= nil and method ~= nil then
    local result, failure = method(message.params)
    send({ id = message.id, result = result, error = failure })
  elseif message.id ~= nil and message.method ~= nil then
    send({ id = message.id, error = { code = -32601, message = "Not in the script" } })
  end
end
