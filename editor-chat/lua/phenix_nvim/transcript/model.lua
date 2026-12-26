local M = {}

local function snake(value)
  if type(value) ~= "string" then
    return value
  end
  return value:gsub("(%l)(%u)", "%1_%2"):lower()
end

local function variant_kind(value)
  return type(value) == "table" and snake(value.kind) or nil
end

local function role_name(role)
  local kind = variant_kind(role)
  if type(kind) == "string" then
    return kind
  end
  return tostring(role or "unknown"):lower()
end

local function id(prefix, suffix)
  return prefix .. suffix
end

local function upsert(projection, node)
  if projection.nodes[node.id] == nil then
    table.insert(projection.order, node.id)
  end
  projection.nodes[node.id] = node
  return node.id
end

local function message_text(content)
  local parts = {}
  for _, part in ipairs(content or {}) do
    local kind = snake(part.kind)
    if kind == "text" then
      table.insert(parts, part.text or "")
    elseif kind == "resource" then
      local label = part.uri or "resource"
      if part.text ~= nil then
        table.insert(parts, part.text)
      else
        table.insert(parts, "[resource: " .. label .. "]")
      end
    elseif kind == "image" then
      table.insert(parts, "[image: " .. tostring(part.mime_type or "unknown") .. "]")
    end
  end
  return table.concat(parts)
end

local function message_id(projection, sequence)
  return id(projection.prefix, "sequence:" .. sequence)
end

local function assistant_id(projection, execution_id)
  return id(projection.prefix, "execution:" .. execution_id .. ":assistant")
end

local function execution_state_id(projection, execution_id)
  return id(projection.prefix, "execution:" .. execution_id .. ":state")
end

local function tool_id(projection, execution_id, call_id)
  return id(projection.prefix, "execution:" .. execution_id .. ":tool:" .. call_id)
end

local function diagnostic_id(projection, sequence)
  return id(projection.prefix, "sequence:" .. sequence .. ":diagnostic")
end

local function review_id(projection, review_id_value)
  return id(projection.prefix, "review:" .. review_id_value)
end

---@param flat? boolean leave the work with agents where it happened
function M.new(session_id, flat)
  local prefix = session_id and ("session:" .. session_id .. ":") or ""
  return {
    session_id = session_id,
    flat = flat,
    prefix = prefix,
    sequence = 0,
    order = {},
    nodes = {},
    streaming_execution_id = nil,
    -- Per execution, how many pieces its text has so far, and which piece the
    -- next words belong to. A tool call ends a piece, so that text and calls
    -- stay in the order they happened.
    pieces = {},
    open_piece = {},
    -- The names of the agents that this session started, with their numbers.
    started = {},
    -- The node for the work with agents since the last prompt, and for each
    -- agent the latest such node that it is part of.
    agents = nil,
    latest = {},
  }
end

-- `workspace-read (local)` is the tool `workspace-read` of the environment `local`.
function M.split_title(title)
  title = tostring(title or "unknown")
  local name, environment = title:match("^(%S+) %(([^()]+)%)$")
  return name or title, environment
end

-- A remark such as "I passed it on." is part of directing agents once that goes
-- on. A longer text may be a result, and a question needs the user.
local REMARK = 200

local function is_remark(node)
  return node ~= nil and node.kind == "message" and node.role == "assistant" and #node.text <= REMARK
    and not vim.trim(node.text):find("[\n?]")
end

-- Calls and reports of agents would bury the conversation with the user, so
-- they share a node. It stays where the first one was.
local function add_to_agents(projection, node)
  if projection.flat then
    return upsert(projection, node)
  end
  local group = projection.nodes[projection.agents]
  if group == nil then
    group = { id = node.id .. ":agents", kind = "agents", children = {} }
    projection.agents = upsert(projection, group)
  else
    local last = projection.nodes[projection.order[#projection.order]]
    if group.reported and last.id ~= group.announcement and is_remark(last) then
      table.remove(projection.order)
      table.insert(group.children, last.id)
      last.group = group.id
      projection.folded = true
    end
  end
  projection.open_piece = {}
  if node.agent ~= nil then
    projection.latest[node.agent] = group.id
  end
  table.insert(group.children, node.id)
  node.group = group.id
  if node.kind == "report" and not group.reported then
    -- What the user heard about the start stays.
    group.reported, group.announcement = true, projection.order[#projection.order]
  end
  projection.nodes[node.id] = node
  return group.id
end

local function apply_execution(projection, execution_id, change)
  local kind = variant_kind(change)
  if kind == "state" then
    local state = variant_kind(change.state) or "unknown"
    local node_id = execution_state_id(projection, execution_id)
    local changed = upsert(projection, {
      id = node_id,
      kind = "execution",
      execution_id = execution_id,
      state = state,
    })
    if state == "completed" or state == "cancelled" or state == "failed" then
      if projection.streaming_execution_id == execution_id then
        projection.streaming_execution_id = nil
      end
    end
    return changed
  end
  if kind == "tool_call" then
    projection.open_piece = {}
    local name, environment = M.split_title(change.callable_id)
    local node = {
      id = tool_id(projection, execution_id, change.call_id),
      kind = "tool",
      execution_id = execution_id,
      call_id = change.call_id,
      callable_id = change.callable_id,
      name = name,
      environment = environment,
      state = "running",
      input = change.input,
    }
    if not name:find("^agent%-") then
      return upsert(projection, node)
    end
    local agent = type(node.input) == "table" and node.input.name or nil
    if type(agent) == "string" then
      if name == "agent-start" and projection.started[agent] == nil then
        projection.started[agent] = vim.tbl_count(projection.started) + 1
      end
      node.agent, node.number = agent, projection.started[agent]
    end
    return add_to_agents(projection, node)
  end
  if kind == "tool_result" or kind == "tool_failed" then
    local node_id = tool_id(projection, execution_id, change.call_id)
    local node = projection.nodes[node_id]
    if node == nil or node.kind ~= "tool" then
      return nil, "tool result targets unknown call " .. tostring(change.call_id)
    end
    node.state = kind == "tool_result" and "completed" or "failed"
    node.output = kind == "tool_result" and change.output or change.error
    return node_id
  end
  if kind == "progress" then
    local node_id = execution_state_id(projection, execution_id)
    local node = projection.nodes[node_id]
    if node == nil then
      node = {
        id = node_id,
        kind = "execution",
        execution_id = execution_id,
        state = "running",
      }
      upsert(projection, node)
    end
    node.message = change.message
    node.fraction = change.fraction
    return node_id
  end
  return nil, "unsupported execution change " .. tostring(kind)
end

function M.apply(projection, update)
  if type(update) ~= "table" or type(update.sequence) ~= "number" then
    return nil, "session update is missing a sequence"
  end
  if projection.session_id ~= nil and update.session_id ~= projection.session_id then
    return nil, "session update targets a different session"
  end
  local expected = projection.sequence + 1
  if update.sequence ~= expected then
    return nil, string.format("transcript sequence gap: expected %d, got %d", expected, update.sequence)
  end

  local change = update.update
  local kind = variant_kind(change)
  if kind == nil then
    return nil, "session update is missing a variant kind"
  end

  local changed
  local err
  if kind == "message" then
    local role = role_name(change.message and change.message.role)
    local text = message_text(change.message and change.message.content)
    if role == "assistant" and projection.streaming_execution_id ~= nil then
      local streaming_id = assistant_id(projection, projection.streaming_execution_id)
      local streaming = projection.nodes[streaming_id]
      if (projection.pieces[projection.streaming_execution_id] or 0) > 1 then
        -- The whole text again; its pieces are already in place.
        changed = projection.open_piece[projection.streaming_execution_id] or streaming_id
        projection.nodes[changed].final = true
      elseif streaming ~= nil and streaming.kind == "message" then
        streaming.text = text
        streaming.content = change.message.content
        streaming.final = true
        changed = streaming_id
      end
    end
    if changed == nil then
      local node = {
        id = message_id(projection, update.sequence),
        kind = "message",
        role = role,
        origin = change.origin,
        text = text,
        content = change.message and change.message.content or {},
        final = true,
      }
      -- An agent of this session answers. In the chat of an agent, the words
      -- of the session that started it are the prompt.
      if node.origin ~= nil and projection.started[node.origin.name] then
        node.kind, node.agent = "report", node.origin.name
        node.number = projection.started[node.agent]
        changed = add_to_agents(projection, node)
      else
        if role == "user" then
          projection.agents = nil
        end
        changed = upsert(projection, node)
      end
    end
  elseif kind == "attachment" then
    local node = projection.nodes[projection.order[#projection.order]]
    if node == nil or node.kind ~= "message" or node.role ~= "user" then
      node = { id = message_id(projection, update.sequence), kind = "message", role = "user",
        text = "", content = {}, final = true }
      upsert(projection, node)
    end
    node.images = node.images or {}
    table.insert(node.images, change.content)
    changed = node.id
  elseif kind == "text_delta" then
    local execution_id = change.execution_id
    local node = projection.nodes[projection.open_piece[execution_id]]
    local text = change.text or ""
    if node == nil then
      -- Models put blank lines around a tool call. They begin no piece.
      text = text:gsub("^%s*\n", "")
      if text:match("%S") then
        local piece = (projection.pieces[execution_id] or 0) + 1
        projection.pieces[execution_id] = piece
        node = {
          id = assistant_id(projection, execution_id) .. (piece > 1 and ":" .. piece or ""),
          kind = "message",
          role = "assistant",
          text = "",
          content = {},
          final = false,
          execution_id = execution_id,
          continued = piece > 1 and projection.order[#projection.order] ~= projection.agents,
        }
        projection.open_piece[execution_id] = upsert(projection, node)
      end
    end
    if node ~= nil then
      node.text = node.text .. text
      projection.streaming_execution_id = execution_id
    end
    changed = node ~= nil and node.id
  elseif kind == "execution" then
    changed, err = apply_execution(projection, change.execution_id, change.update)
  elseif kind == "diagnostic" then
    local diagnostic = change.diagnostic or {}
    projection.open_piece = {}
    changed = upsert(projection, {
      id = change.replaces_echo and message_id(projection, change.replaces_echo)
        or diagnostic_id(projection, update.sequence),
      kind = "diagnostic",
      severity = role_name(diagnostic.severity),
      code = diagnostic.code,
      message = diagnostic.message,
      resource = diagnostic.resource,
    })
  elseif kind == "review" then
    local review = change.review or {}
    if type(review.id) ~= "string" or review.id == "" then
      err = "review update is missing review id"
    else
      changed = upsert(projection, {
        id = review_id(projection, review.id),
        kind = "review",
        review = review,
      })
    end
  elseif kind == "renamed" or kind == "closed" then
    changed = false
  else
    err = "unsupported session change " .. tostring(kind)
  end

  if err ~= nil then
    return nil, err
  end
  projection.sequence = update.sequence
  local node = projection.nodes[changed]
  if node == nil then
    return changed
  end
  node.time = node.time or update.time
  return node.group or changed
end

function M.rebuild(session_projection, flat)
  if type(session_projection) ~= "table" or type(session_projection.session) ~= "table" then
    return nil, "invalid session projection"
  end
  local session_id = session_projection.session.session_id
  if type(session_id) ~= "string" or session_id == "" then
    return nil, "session projection is missing session id"
  end
  local projection = M.new(session_id, flat)
  for _, update in ipairs(session_projection.updates or {}) do
    local _, err = M.apply(projection, update)
    if err ~= nil then
      return nil, err
    end
  end
  if projection.sequence ~= (session_projection.through_sequence or 0) then
    return nil, string.format(
      "session projection watermark mismatch: reduced %d, expected %d",
      projection.sequence,
      session_projection.through_sequence or 0
    )
  end
  return projection
end

function M.sync(projection, session_projection)
  if projection.session_id ~= session_projection.session.session_id then
    return nil, "selected session changed"
  end
  local watermark = session_projection.through_sequence or 0
  if watermark < projection.sequence then
    return nil, "session projection moved backwards"
  end
  if watermark == projection.sequence then
    return {}
  end

  local changed = {}
  for _, update in ipairs(session_projection.updates or {}) do
    if update.sequence > projection.sequence then
      local node_id, err = M.apply(projection, update)
      if err ~= nil then
        return nil, err
      end
      if node_id then
        changed[node_id] = true
      end
    end
  end
  if projection.sequence ~= watermark then
    return nil, string.format("session projection suffix did not reach watermark %d", watermark)
  end
  local ordered = {}
  for _, node_id in ipairs(projection.order) do
    if changed[node_id] then
      table.insert(ordered, node_id)
    end
  end
  return ordered
end

return M
