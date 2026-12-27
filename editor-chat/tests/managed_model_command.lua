-- :Phenix model on a host that binds one model to a conversation.
local source = debug.getinfo(1, "S").source:sub(2)
local tree = dofile(vim.fs.joinpath(vim.fs.dirname(source), "tree_driver.lua"))
local calls, switchable, answer = {}, false, nil
-- What the runtime offers now, and what it says to a new or a loaded session.
local profiles, revision, refuse_new, refuse_load = {}, 7, nil, nil
local function offer(model)
  return { anonymous = true, provider_id = "claude-code", connection_id = "local",
    protocol_id = "claude-code", model_id = model }
end
local haiku, opus = offer("haiku"), offer("opus")
package.loaded["phenix_client.acp"] = {
  new = function()
    return {
      start = function(_, cb)
        cb({ session_operations = { new = true, load = true, send = true, cancel = true },
          management = { managed_session_selection = true, session_model_switch = switchable,
            anonymous_models = { haiku, opus } } })
      end,
      call = function(_, method, params, cb)
        calls[#calls + 1] = method
        if method == "credentials.capabilities" then
          cb({ profiles = profiles })
        elseif method == "providers.list" then
          cb({ providers = { { id = "claude-code", connections = {
            { id = "local", label = "Claude plan" } } },
            { id = "openrouter", connections = { { id = "api", label = "OpenRouter", auth_methods = {
              { id = "api-key", label = "API key", kind = "ApiKey" } } } } } } })
        elseif method == "providers.models" then
          if #profiles == 0 then
            cb(nil, { kind = "remote", provider_code = "AuthenticationRequired", message = "x" })
          else
            cb({ profile_id = "p1", revision = revision, models = { { id = "free", label = "Free",
              connection_id = "api", protocol_id = "chat", selectable = true, efforts = { "low", "high" } } } })
          end
        elseif method == "sessions.new" then
          calls.created = params.selection
          if refuse_new then
            cb(nil, refuse_new)
          else
            cb({ session_id = "managed-" .. #calls })
          end
        elseif method == "sessions.load" then
          if refuse_load and params.selection == nil then cb(nil, refuse_load) return end
          calls.switched = params
          cb({ session_id = params.session_id })
        elseif method == "sessions.send" then
          answer = cb
        else
          cb(nil, { kind = "unsupported", message = method })
        end
      end,
      subscribe = function() return function() end end,
      close = function() end,
    }
  end,
}
local notices = {}
vim.notify = function(message) notices[#notices + 1] = message end
vim.cmd("runtime plugin/phenix.lua")
local frontend = require("phenix_nvim")
frontend.setup({ auto_connect = true, command = "fake-managed-acp" })
local runtime = require("phenix_nvim.runtime")
local sidebar = require("phenix_nvim.sidebar")

local function count(method)
  return #vim.tbl_filter(function(call) return call == method end, calls)
end
local function above_prompt()
  local win = sidebar.current_surface().compose_win
  return vim.api.nvim_eval_statusline(vim.wo[win].winbar, { winid = win, use_winbar = true }).str
end
local function write(text)
  vim.api.nvim_buf_set_lines(vim.api.nvim_win_get_buf(sidebar.current_surface().compose_win), 0, -1,
    false, { text })
end

-- A model can be chosen before there is a chat or even a window.
vim.cmd("Phenix model")
tree.press("q")
assert(#notices == 0 and count("sessions.new") == 0, vim.inspect(notices))
vim.cmd("Phenix model")
tree.pick("Claude plan", "haiku")
assert(sidebar.current_surface() == nil and count("sessions.new") == 0)
assert(notices[1] == "Phenix model: Claude plan / haiku", vim.inspect(notices))

-- A new chat shows it, and the first prompt goes there without a question.
vim.cmd("Phenix new")
local surface = assert(sidebar.current_surface())
assert(surface.session_id == nil and above_prompt():find("haiku · Claude plan", 1, true), above_prompt())
write("hello")
vim.cmd("Phenix send")
assert(not tree.open() and vim.deep_equal(calls.created, haiku))
local first = surface.session_id
assert(first and runtime.active_session() == first)
assert(runtime.status().model_name == "Claude plan / haiku")
answer({ stop_reason = "end_turn" })

-- An older host fixes the model: say so, never replace the conversation.
notices = {}
vim.cmd("Phenix model")
assert(not tree.open() and surface.session_id == first)
assert(#notices == 1 and notices[1]:find(":Phenix session new", 1, true), vim.inspect(notices))

-- In an empty chat the choice is for that chat, not for the one before.
vim.cmd("Phenix session new")
assert(not tree.open() and surface.session_id == nil and runtime.active_session() == nil)
assert(vim.api.nvim_buf_get_name(0):find("compose", 1, true))
vim.cmd("Phenix model")
tree.enter("opus")
assert(surface.session_id == nil and calls.switched == nil and count("sessions.new") == 1)
assert(above_prompt():find("opus", 1, true), above_prompt())

-- The next start of the editor knows it, too.
local last_model = require("phenix_nvim.last_model")
package.loaded["phenix_nvim.last_model"] = nil
assert(vim.deep_equal(require("phenix_nvim.last_model").get().selection, opus))
package.loaded["phenix_nvim.last_model"] = last_model

-- A current host continues the same conversation with the chosen model.
runtime.disconnect()
switchable, notices = true, {}
vim.cmd("Phenix session new")
vim.cmd("Phenix model")
tree.pick("Claude plan", "haiku")
frontend.new_session()
local id = surface.session_id
notices = {}
vim.cmd("Phenix model")
tree.press("q")
assert(calls.switched == nil and #notices == 0)
vim.cmd("Phenix model")
tree.enter("opus")
assert(calls.switched.session_id == id and vim.deep_equal(calls.switched.selection, opus))
assert(surface.session_id == id and runtime.status().model_name == "Claude plan / opus")
assert(notices[1] == "Phenix model: Claude plan / opus", vim.inspect(notices))

-- Not while an answer is being written.
runtime.prompt(id, { { kind = "text", text = "hi" } })
assert(runtime.status().execution_state == "running")
vim.cmd("Phenix model")
assert(not tree.open() and notices[2]:find(":Phenix cancel", 1, true), vim.inspect(notices))
answer({ stop_reason = "end_turn" })
assert(runtime.status().execution_state == nil)

-- Accounts and models are one list. Signing in works during an answer, and
-- "x" signs out after a question.
profiles = { { provider_id = "openrouter", connection_id = "api", profile_id = "p1", import = true,
  revoke = true } }
local function text() return table.concat(tree.lines(), "\n") end
vim.cmd("Phenix model")
tree.press("h")
local models = text()
tree.press("q")
for _, command in ipairs({ "Phenix auth", "Phenix providers" }) do
  vim.cmd(command)
  assert(tree.open() and text() == models, text())
  tree.press("q")
end

-- An account's model: a new chat takes the present revision of its catalog.
vim.cmd("Phenix session new")
vim.cmd("Phenix model")
tree.pick("OpenRouter", "Free")
revision = 8
runtime.disconnect()
vim.cmd("Phenix session new")
frontend.new_session()
assert(not tree.open() and calls.created.model_id == "free" and calls.created.revision == 8)

-- Its effort, for the running chat and for the next one.
notices = {}
revision = 9
vim.cmd("Phenix effort high")
assert(calls.switched.session_id == surface.session_id and calls.switched.selection.effort == "high"
  and calls.switched.selection.model_id == "free", vim.inspect(calls.switched))
assert(notices[1] == "Phenix model: OpenRouter / Free, high", vim.inspect(notices))
assert(vim.deep_equal(vim.fn.getcompletion("Phenix effort ", "cmdline"), { "default", "low", "high" }))
vim.cmd("Phenix effort most")
assert(notices[2]:find("no effort most, but default, low, high", 1, true), vim.inspect(notices))
runtime.prompt(surface.session_id, { { kind = "text", text = "hi" } })
vim.cmd("Phenix effort low")
assert(notices[3]:find(":Phenix cancel", 1, true), vim.inspect(notices))
answer({ stop_reason = "end_turn" })
vim.cmd("Phenix session new")
vim.cmd("Phenix effort low")
assert(surface.session_id == nil and above_prompt():find("Free, low", 1, true), above_prompt())
frontend.new_session()
assert(calls.created.effort == "low", vim.inspect(calls.created))

local asked, reply
vim.ui.select = function(items, options, callback) asked, reply = options.prompt, callback end
vim.cmd("Phenix auth")
vim.api.nvim_win_set_cursor(0, { vim.fn.search("OpenRouter", "w"), 0 })
tree.press("x")
assert(asked:find("Sign out of OpenRouter?", 1, true), asked)
reply("Cancel")
assert(count("credentials.revoke") == 0 and tree.open())
tree.press("x")
profiles = {}
reply("Sign out")
assert(count("credentials.revoke") == 1)
assert(text():match("OpenRouter +󰌆 API key"), text())
tree.press("q")

-- Its model cannot be used now. The next chat asks and says why.
vim.cmd("Phenix session new")
write("draft")
vim.cmd("Phenix send")
assert(tree.open() and vim.wo.winbar:find("OpenRouter / Free, low is not available", 1, true), vim.wo.winbar)
tree.press("q")
assert(surface.session_id == nil)
assert(vim.api.nvim_buf_get_lines(vim.api.nvim_win_get_buf(surface.compose_win), 0, 1, false)[1] == "draft")

-- The host can refuse what the list still offers.
last_model.set({ label = "Claude plan / opus", selection = opus })
refuse_new = { kind = "remote", code = -32602, message = "no" }
vim.cmd("Phenix send")
assert(tree.open() and vim.wo.winbar:find("not available", 1, true))
refuse_new = nil
tree.enter("haiku")
assert(surface.session_id and vim.deep_equal(calls.created, haiku))
answer({ stop_reason = "end_turn" })

-- Another model does not help with a chat that is open somewhere else.
refuse_load, notices = { kind = "remote", code = -32602, message = "open elsewhere", in_use = true }, {}
require("phenix_nvim.actions").load_session("saved")
assert(not tree.open() and #notices == 1 and notices[1] == "open elsewhere", vim.inspect(notices))

-- A saved chat whose model is gone goes on with another one.
refuse_load, notices = { kind = "remote", code = -32602, message = "refused" }, {}
require("phenix_nvim.actions").load_session("saved")
assert(tree.open() and vim.wo.winbar:find("cannot use its model", 1, true), vim.wo.winbar)
tree.press("q")
assert(#notices == 1 and notices[1] == "refused", vim.inspect(notices))
require("phenix_nvim.actions").load_session("saved")
tree.pick("Claude plan", "opus")
assert(calls.switched.session_id == "saved" and vim.deep_equal(calls.switched.selection, opus))
assert(surface.session_id == "saved" and runtime.active_session() == "saved")
frontend.disconnect()
print("Managed :Phenix model chooses for the next chat or continues this one")
