-- three_pane: a symmetric three-column layout for Rex.
--   left  = file manager (yazi by default)
--   mid   = the pane you run it from (keep your agent / editor here)
--   right = a plain shell for commands
-- Usage: rex do three_pane [dir=PATH] [side=0.22] [files=yazi] [block=BLOCK_ID]
-- Rex re-balances a row after it draws new panes, so use the `three-pane`
-- wrapper script (same folder) to get exact widths.
rex.action{
  name = "three_pane",
  title = "Three panes: files | current | shell",
  description = "File manager on the left, shell on the right, equal widths",
  args = { dir = "string?", block = "string?", side = "number?", files = "string?" },
  run = function(ctx, args)
    local flavor = "com.superlogical.terminal.shell"
    local getenv = (os and os.getenv) or function() return nil end
    local mid = args.block or ctx.block_id
    local side = args.side or 0.22
    if side <= 0 or side >= 0.5 then error("side must be between 0 and 0.5", 0) end
    local dir = args.dir
    if dir ~= nil and dir:sub(1, 1) == "~" then
      local home = getenv("HOME")
      if home == nil then error("cannot expand ~ (HOME is not set); pass an absolute dir", 0) end
      dir = home .. dir:sub(2)
    end
    if dir == nil then
      local r = rex.block.call("com.superlogical.terminal", "pwd", {}, mid)
      if type(r) == "table" then dir = r.pwd or r.path or r.cwd end
      if type(r) == "string" then dir = r end
    end
    local shell = getenv("SHELL") or "/bin/zsh"
    local files = args.files or "yazi"
    local opts = function(cmd)
      local o = {}
      if dir ~= nil then o.cwd = dir end
      if cmd ~= nil then o.command = cmd end
      return o
    end
    -- run the file manager through a login shell so Homebrew/Nix paths are found
    local l, err = rex.session.new_split{
      anchor_id = mid, direction = "horizontal", side = "before", ratio = side, focus = false,
      layout = rex.layout.block{ flavor = flavor, label = "files",
        options = opts({ shell, "-lc", "exec " .. files }) },
    }
    if err ~= nil then error(err, 0) end
    local r, err2 = rex.session.new_split{
      anchor_id = mid, direction = "horizontal", side = "after", ratio = (1 - 2 * side) / (1 - side), focus = false,
      layout = rex.layout.block{ flavor = flavor, label = "cmd", options = opts(nil) },
    }
    if err2 ~= nil then error(err2, 0) end
    return { left = l.block_ids[1], mid = mid, right = r.block_ids[1], dir = dir }
  end,
}
