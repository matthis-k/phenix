-- Choosing a model is like choosing a file in folders. What works now comes
-- first, what needs a sign-in second.
return scenario("choose a model before a session exists", {
  keys(":Phenix<CR>"),
  wait_for({ type = "text", text = "● ready" }),
  -- Opening a chat asks for nothing.
  expect_no({ type = "window", filetype = "phenix-tree" }),

  keys("<Esc><Space>pm", { interval_ms = 100 }),
  wait_for({ type = "window", filetype = "phenix-tree", current = true }),
  wait_for({ type = "text", text = "Authenticated", window = 0 }),
  expect({ type = "text", text = "Supported", window = 0 }),
  -- Each way to pay has its own folder. Claude Code itself reports that
  -- nobody is signed in.
  wait_for({ type = "text", text = "not ready", window = 0 }),
  expect({ type = "text", text = "OAuth", window = 0 }),
  expect({ type = "text", text = "API key", window = 0 }),
  expect({ type = "text", text = "Claude plan ", window = 0 }),
  expect({ type = "text", text = "Anthropic API ", window = 0 }),
  expect({ type = "text", text = "ChatGPT plan ", window = 0 }),
  expect({ type = "text", text = "OpenAI API ", window = 0 }),
  look({ window = 0 }),

  -- Into a folder and back.
  keys("gg<CR>"),
  wait_for({ type = "window", title = "Choose a model / OVHcloud" }),
  expect({ type = "text", text = "..", window = 0 }),
  look({ window = 0 }),
  keys("h"),
  wait_for_no({ type = "window", title = "/ OVHcloud" }),
  expect({ type = "text", text = "Supported", window = 0 }),

  -- The choice shows above the prompt. No session exists yet.
  keys("gg<CR>"),
  wait_for({ type = "window", title = "Choose a model / OVHcloud" }),
  keys("<CR>"),
  wait_for_no({ type = "window", filetype = "phenix-tree" }),
  wait_for({ type = "text", text = "Olala-v1.0-mini-7A1B · OVHcloud" }),
  expect({ type = "text", text = "1 new chat" }),
  look(),

  -- Accounts are the same folders.
  keys("<Space>pa", { interval_ms = 100 }),
  wait_for({ type = "window", title = "Accounts and models", current = true }),
  wait_for({ type = "text", text = "Supported", window = 0 }),
  expect({ type = "text", text = "OVHcloud ", window = 0 }),
  expect({ type = "text", text = "ChatGPT plan ", window = 0 }),
  expect({ type = "text", text = "OpenRouter ", window = 0 }),
  look({ window = 0 }),
  keys("q"),
  wait_for_no({ type = "window", filetype = "phenix-tree" }),
})
