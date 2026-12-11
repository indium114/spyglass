# Developing a Lens

Lenses are written in _Lua_ 5.5. they are stored in `~/.config/spyglass/lenses`. The builtin lenses can be disabled by compiling with `--no-default-features` and selecting the ones you want to keep.

To write a Lens, you should implement it as such:

```lua
return {
  name = "lens_name_here",
  shortName = "l", -- an shorter alternative alias for the lens, ideally 1-3 letters long
  explicitCall = false, -- if true, the lens must specificly be queried for using the name# filter syntax
  caseSensitive = false, -- if true, the lens will receive the original query. if false, it will receive the downcased query
  search = function(query)
    local results = {}

    -- determine results here

    return results
  end,
}
```

A `result` (member of the returned results table) should look like this:

```lua
{
  id = "foo", -- a unique id for each result
  title = "Foo", -- the pretty, user-facing title
  description = "An example result", -- the description that shows to the right of the pipe | character in the result list
  icon = "", -- a nerd-font icon for the result
  meta = "foo bar baz qux", -- not shown to the user, but useful for storing any additional information you need (currently unused but may be useful in future)
  enter = "notify-send hello", -- the shell (sh) command to run when the user presses <enter>
  alternate = nil, -- an optional value, the same as enter but run when the user presses <tab> instead
  image = nil, -- an optional value, an absolute path to an image to use as the icon instead of the nerd-font one defined in the `icon` field
}
```

If `result.image` exists, Spyglass tries to load an image from the path given, if this fails, or `image` does not exist, it instead falls back what is given in `icon`

---

To aid in development, a few primitives exist:

- `spyglass.toml(string) -> {}`: parses the input string as toml and returns a table
- `spyglass.json(string) -> {}`: same as toml but with json instead
- `spyglass.files(string) -> {}`: takes in a directory path and returns the list of _files_ in it
- `spyglass.icon_lookup(string) -> string`: resolves the full path of an icon from its name
- `spyglass.desktop_apps() -> {{}}`: resolves `.desktop` entries
