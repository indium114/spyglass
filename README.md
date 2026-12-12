# NOTICE: MIGRATED TO [TANGLED](https://tangled.org/did:plc:bwl4vocrduxkgia7ytjuy2cx)

# spyglass

![Screenshot of spyglass](assets/spyglass.png)

**spyglass** is an extensible TUI search tool written in *Rust*, inspired by [fsel](https://github.com/mjoyufull/fsel), [Raycast](https://raycast.com) and [Vicinae](https://vicinae.com)

## Installation

> [!NOTE]
> configure your theme and image workers in `~/.config/spyglass/globalconfig.toml` before launching for the first time

> [!NOTE]
> You may be confused as to why your applications don't show in the list. \
> To add application entries, see [Configuring the apps# lens](docs/lenses/apps.md)

### with Nix

Simply add the repo to your flake inputs...

```nix
inputs = {
  spyglass = {
    url = "github:indium114/spyglass";
    inputs.nixpkgs.follows = "nixpkgs";
  }
};
```

...and pass it into your `environment.systemPackages`...

```nix
environment.systemPackages = [
  inputs.spyglass.packages.${pkgs.stdenv.hostPlatform.system}.spyglass
];
```

### with Cargo

Simply run the following command:

```shell
cargo install --git https://github.com/indium114/spyglass
```

> [!NOTE]
> Ensure that `~/.cargo/bin` is in your $PATH

## Setup

1. Create `~/.config/spyglass/globalconfig.toml`, see [here](/docs/home.md) for an example
2. If you don't use `cliphist`, drop into a shell with it (e.g. `nix shell nixpkgs#cliphist`) and run `cliphist wipe` so that it writes a blank database and the clipboard# lens doesn't complain.
3. Create `~/.config/spyglass/web/config.toml` and fill it as per [the docs](/docs/lenses/web.md)
4. Create the directories `~/.config/spyglass/applications` and `~/.config/spyglass/lenses` even if you have no intention of using them.

## Basic Navigation

- `Type` to search in insert mode (default)
- Use `Up/Down` or `Ctrl+k/j` to select results in insert or normal mode
- Use `k/j` to select results in normal mode
- Search a specific lens with `lensname#query` or `query@lensname`
  - e.g. `apps#` for apps
- Press `?` to see a list of available lenses, as well as the version of spyglass you have installed
  - next to each lens, you'll see its `shortName` alias as well as its _attribute chips_, as follows:
    - `[b]`: the lens is built-in with spyglass. you can disable the ones you don't want by compiling with `--no-default-features --features <the ones you want to keep>`
    - `[e]`: the lens has explicitCall enabled. to search with it, you need to specificly query it with the `lens#query` or `query@name` filter syntax
    - `[c]`: the lens is case-sensitive
- Press `Tab` to run an alternate action on certain entries
  - e.g. the `clipboard#` lens allows you to press `Tab` on a clipboard entry to wipe the clipboard history
- Press `Escape` to switch from _insert_ to _normal_ mode
- Press `i` or `;` to switch from normal mode to insert mode

## Documentation

For instructions on how to configure the default lenses, see the [documentation home](/docs/home.md)
