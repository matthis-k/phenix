-- Choosing a model is like choosing a file in folders. What works now comes
-- first, what needs a sign-in second.
return scenario("choose a model before sending", {
  keys(":Phenix<CR>"),
  wait_for({ type = "text", text = "● ready" }),
  -- Opening a chat asks for nothing.
  expect_no({ type = "window", filetype = "phenix-tree" }),

  keys("<Esc><Space>pm", { interval_ms = 100 }),
  wait_for({ type = "window", filetype = "phenix-tree", current = true }),
  wait_for({ type = "text", text = "Ready to use", window = 0 }),
  expect({ type = "text", text = "Claude Code/", window = 0 }),
  expect({ type = "text", text = "Sign in to use", window = 0 }),
  expect({ type = "text", text = "ChatGPT/", window = 0 }),
  expect({ type = "text", text = "OpenAI API/", window = 0 }),
  look({ window = 0 }),

  -- Into a folder and back.
  keys("j<CR>"),
  wait_for({ type = "window", title = "Choose a model / OVHcloud" }),
  expect({ type = "text", text = "..", window = 0 }),
  look({ window = 0 }),
  keys("h"),
  wait_for_no({ type = "window", title = "/ OVHcloud" }),
  expect({ type = "text", text = "Sign in to use", window = 0 }),

  keys("q"),
  wait_for_no({ type = "window", filetype = "phenix-tree" }),
})
