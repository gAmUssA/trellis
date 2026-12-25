-- trellis actions for Rex: open the bean board beside the focused pane.
--
-- Load it from your own ~/.config/rex/init.lua (trellis never edits it).
-- `trellis rex-snippet` prints the lines; with Homebrew on Apple Silicon:
--
--   package.path = package.path .. ";/opt/homebrew/share/trellis/?.lua"
--   require("trellis").setup{
--     bin = "/opt/homebrew/bin/trellis",
--     key = "ctrl+space>b",          -- optional
--     tree = true,                   -- optional: open in the tree by parent
--   }
--
-- then run `rex config reload`. Actions: trellis_board (Enter starts an agent
-- team, in any git project) and trellis_demo (Enter opens a stand-in agent
-- that calls no model); trellis_team is kept as an alias of trellis_board.
-- Each opens trellis in a split for the focused terminal's directory.

local M = {}

local TERMINAL = "com.superlogical.terminal"
local SHELL = "com.superlogical.terminal.shell"

-- A reported directory as a path: OSC 7 sends a file:// URL with percent
-- escapes; a plain path passes through.
function M.decode_pwd(pwd)
  local path = pwd:gsub("^file://[^/]*", "")
  path = path:gsub("%%(%x%x)", function(hex) return string.char(tonumber(hex, 16)) end)
  return path
end

-- The terminal's directory from its `pwd` and `process` replies: the
-- reported directory, else the cwd of its foreground or child process (a new
-- shell may not have reported one yet), else nil.
function M.pick_dir(pwd_res, process_res)
  if type(pwd_res) == "table" and pwd_res.pwd ~= nil and pwd_res.pwd ~= "" then
    return M.decode_pwd(pwd_res.pwd)
  end
  if type(process_res) == "table" then
    local fg, child = process_res.foreground, process_res.child
    return (type(fg) == "table" and fg.cwd) or (type(child) == "table" and child.cwd) or nil
  end
  return nil
end

local function call(method, block_id)
  local ok, res = pcall(rex.block.call, TERMINAL, method, { block_id = block_id })
  if ok then
    return res
  end
  return nil
end

-- The focused terminal's directory, or nil.
local function focused_dir(ctx)
  if ctx.block_id == nil then
    return nil
  end
  return M.pick_dir(call("pwd", ctx.block_id), call("process", ctx.block_id))
end

local function open_board(ctx, opts, demo)
  local dir = focused_dir(ctx) or os.getenv("HOME")
  local command = { opts.bin or "trellis" }
  if opts.tree then
    table.insert(command, "--tree")
  end
  if demo then
    table.insert(command, "--demo")
  end
  table.insert(command, dir)
  local _, err = rex.session.new_split{
    anchor_id = ctx.block_id,
    direction = "horizontal",
    side = "after",
    ratio = 0.6,
    focus = true,
    layout = { block = { flavor = SHELL, label = "trellis", options = { command = command, cwd = dir } } },
  }
  if err ~= nil then
    error("trellis: could not open the board: " .. tostring(err), 0)
  end
end

function M.setup(opts)
  opts = opts or {}
  rex.action{
    name = "trellis_board",
    title = "trellis: Open Bean Board",
    description = "Open trellis for the focused terminal's beans project; Enter starts an agent team.",
    category = "trellis",
    keywords = "beans board agents team trellis",
    run = function(ctx) open_board(ctx, opts, false) end,
  }
  rex.action{
    name = "trellis_demo",
    title = "trellis: Open Bean Board (demo agent)",
    description = "Open trellis where Enter opens a stand-in agent that calls no model.",
    category = "trellis",
    keywords = "beans board demo fake trellis",
    run = function(ctx) open_board(ctx, opts, true) end,
  }
  -- Kept so bindings made before teams were the default keep working.
  rex.action{
    name = "trellis_team",
    title = "trellis: Open Bean Board (teams)",
    description = "Same as trellis: Open Bean Board.",
    category = "trellis",
    keywords = "beans board agents team trellis",
    run = function(ctx) open_board(ctx, opts, false) end,
  }
  if opts.key ~= nil then
    rex.bind(opts.key, "trellis_board")
  end
end

return M
