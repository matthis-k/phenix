local compose_model = require("phenix_nvim.compose.model")

local default_compose = compose_model.new()

local M = {
  compose = default_compose,
  remembered_compose_cursor = { 1, 0 },
}

---@class phenix.Chat One session buffer: a transcript and its prompt draft.
---@field session_id? string absent until the first prompt creates a session
---@field compose table
---@field compose_cursor integer[]
---@field transcript_key any
---@field transcript_view? table scroll position while another chat is shown
---@field binding_generation integer tells A -> B -> A from "never changed"

---@param options? { compose?: table, compose_cursor?: integer[], transcript_key?: any }
---@return phenix.Chat
function M.new_chat(options)
  options = options or {}
  local chat = {
    session_id = nil,
    compose = options.compose or compose_model.new(),
    compose_cursor = options.compose_cursor or { 1, 0 },
    binding_generation = 0,
  }
  chat.transcript_key = options.transcript_key or chat
  return chat
end

-- The chats of one window. Showing another one ends nothing: every session
-- keeps running, and every chat keeps its draft.
---@param chat? phenix.Chat
function M.new_deck(chat)
  chat = chat or M.new_chat()
  return { chats = { chat }, current = chat }
end

return M
