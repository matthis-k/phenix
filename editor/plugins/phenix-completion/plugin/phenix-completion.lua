local constants = require("constants")

require("blink.cmp").setup({
    enabled = function ()
        return vim.bo.buftype ~= "prompt" and vim.bo.filetype ~= "TelescopePrompt"
            and vim.b.completion ~= false
    end,
    keymap = {
        ["<c-p>"] = { "select_prev", "fallback" },
        ["<c-n>"] = { "select_next", "fallback" },
        ["<cr>"] = { "accept", "fallback" },
        ["<c-y>"] = { "accept", "fallback" },

        -- ["<c-l>"] = { "show_signature", "hide_signature", "fallback" },
        ["<C-b>"] = { "scroll_documentation_up", "fallback" },
        ["<C-f>"] = { "scroll_documentation_down", "fallback" },


        ["<Up>"] = { "select_prev", "fallback" },
        ["<Down>"] = { "select_next", "fallback" },
        ["<c-k>"] = { "snippet_backward", "fallback" },
        ["<c-j>"] = { "snippet_forward", "fallback" },

        ["<C-space>"] = { "show", "hide" },
    },
    completion = {
        list = { selection = { preselect = false, auto_insert = false } },
        menu = {
            border = constants.wins.border,
            draw = {
                columns = { { "kind_icon", "label", "label_description", gap = 1 }, { "kind" } },
            },
        },
    },

    signature = { enabled = true, window = { border = constants.wins.border } },

    cmdline = {
        keymap = {
            ["<c-p>"] = { "select_prev", "show", "fallback" },
            ["<c-n>"] = { "select_next", "show", "fallback" },
            ["<tab>"] = { "select_next", "show", "fallback" },
            ["<s-tab>"] = { "select_prev", "show", "fallback" },

            ["<cr>"] = { "accept", "fallback" },
            ["<c-y>"] = { "accept", "fallback" },

            ["<Up>"] = { "select_prev", "fallback" },
            ["<Down>"] = { "select_next", "fallback" },
            ["<C-space>"] = { "show", "hide" },
        },
    },

    appearance = {
        nerd_font_variant = "mono",
        kind_icons = constants.icons.kinds,
    },
    sources = {
        default = { "lazydev", "lsp", "path", "snippets", "buffer" },
        providers = {
            path = {
                opts = {
                    -- A chat prompt or a scratch buffer has no folder of its own.
                    get_cwd = function (context)
                        local folder = vim.fs.dirname(vim.api.nvim_buf_get_name(context.bufnr))
                        return vim.fn.isdirectory(folder) == 1 and folder or vim.fn.getcwd()
                    end,
                },
            },
            lazydev = {
                name = "LazyDev",
                module = "lazydev.integrations.blink",
                score_offset = 100,
            },
        },
    },
})
